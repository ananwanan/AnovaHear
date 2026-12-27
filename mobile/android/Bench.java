package org.anovahear.bench;

import android.app.Activity;
import android.content.pm.PackageManager;
import android.graphics.Insets;
import android.media.AudioAttributes;
import android.media.AudioDeviceCallback;
import android.media.AudioDeviceInfo;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import static android.Manifest.permission.RECORD_AUDIO;

public final class Bench extends Activity {
    static { System.loadLibrary("bench"); }

    // All JNI calls are serialized by the main looper. No Activity or Java
    // reference is retained on the native side.
    private static native boolean start(int input, int output, boolean wireless,
                                        boolean permission, boolean isolated);
    private static native boolean poll();
    private static native String stop(int reason);
    private static final int MANUAL = 0, REMOTE = 1, PERMISSION = 2, INTERRUPTION = 3,
            ROUTE = 4, BACKGROUND = 5, DEVICE = 6;
    private final Handler main = new Handler(Looper.getMainLooper());
    private AudioManager audio;
    private AudioFocusRequest focus;
    private boolean running;
    private Panel routes;
    private LinearLayout content;
    private CheckBox isolated;
    private TextView status, caption, inventory, result;
    private final Runnable expire = () -> caption.setText(routes.caption(SystemClock.elapsedRealtime()));
    private final Runnable watchdog = new Runnable() {
        @Override public void run() {
            if (!running) return;
            if (!permitted() || audio.isMicrophoneMute()) halt(PERMISSION);
            else if (!poll()) halt(DEVICE);
            else main.postDelayed(this, 25);
        }
    };
    private final AudioDeviceCallback changes = new AudioDeviceCallback() {
        @Override public void onAudioDevicesAdded(AudioDeviceInfo[] devices) { refresh(); }
        @Override public void onAudioDevicesRemoved(AudioDeviceInfo[] devices) { refresh(); }
    };

    private Panel scan() {
        Panel ports = new Panel();
        for (AudioDeviceInfo device : audio.getDevices(AudioManager.GET_DEVICES_ALL)) {
            ports.add(device.getType(), device.getId(), device.isSource(), device.isSink(),
                    device.getAddress());
        }
        return ports;
    }

    private void refresh() {
        halt(ROUTE);
        routes = scan();
        inventory.setText(routes.inventory());
    }

    private boolean permitted() {
        return checkSelfPermission(RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
    }

    @Override public void onRequestPermissionsResult(int code, String[] names, int[] grants) {
        super.onRequestPermissionsResult(code, names, grants);
        if (code == 1) {
            halt(PERMISSION);
            status.setText(permitted() ? "Microphone granted. Muted." : "Microphone denied. Muted.");
        }
    }

    private void halt(int reason) {
        if (running) {
            running = false;
            main.removeCallbacks(watchdog);
            result.setText(stop(reason));
            audio.abandonAudioFocusRequest(focus);
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            status.setText("Muted");
        }
        if (reason == MANUAL) status.setText("Muted");
        if (reason == REMOTE) status.setText("Remote mute: muted");
        isolated.setChecked(false);
        main.removeCallbacks(expire);
        if (routes != null) routes.clear();
        caption.setText("");
    }

    private void arm(Panel.Pair selected) {
        if (running) return;
        boolean confirmed = isolated.isChecked();
        isolated.setChecked(false);
        if (!permitted() || audio.isMicrophoneMute()) {
            status.setText("Microphone unavailable. Muted.");
            return;
        }
        if (!confirmed) {
            status.setText("Confirm isolation first. Muted.");
            return;
        }
        Panel current = scan();
        Panel.Pair check = selected == routes.usb ? current.usb :
                selected == routes.sco ? current.sco : current.ble;
        if (!selected.ready() || !check.ready() || selected.input != check.input ||
                selected.output != check.output) {
            refresh();
            status.setText("Route missing, ambiguous or changed. Muted.");
            return;
        }
        if (audio.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
            status.setText("Focus denied. Muted.");
            return;
        }
        boolean wireless = selected != routes.usb;
        running = true; // halt also releases partially opened endpoints and focus
        if (!start(selected.input, selected.output, wireless, permitted(), confirmed)) {
            halt(DEVICE);
            return;
        }
        status.setText(wireless ? "Silent wireless probe" : "USB bench session active");
        result.setText("");
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        main.post(watchdog);
    }

    private TextView text(String label, int size) {
        TextView value = new TextView(this);
        value.setTextSize(size);
        value.setText(label);
        content.addView(value);
        return value;
    }

    private void button(String label, Runnable action) {
        Button b = new Button(this);
        b.setAllCaps(false);
        b.setText(label);
        b.setOnClickListener(view -> action.run());
        content.addView(b);
    }

    @Override public boolean onKeyDown(int key, KeyEvent event) {
        if (key == KeyEvent.KEYCODE_M) halt(REMOTE);
        else if (key == KeyEvent.KEYCODE_S) remoteStatus();
        else return super.onKeyDown(key, event);
        return true;
    }

    private void remoteStatus() {
        if (running && !poll()) halt(DEVICE);
        status.setText(Panel.remoteStatus(running));
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        audio = getSystemService(AudioManager.class);
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                .setWillPauseWhenDucked(true)
                .setOnAudioFocusChangeListener(change -> {
                    if (change < 0) halt(INTERRUPTION);
                }, main).build();
        content = new LinearLayout(this);
        content.setOrientation(LinearLayout.VERTICAL);
        content.setOnApplyWindowInsetsListener((view, insets) -> {
            Insets edge = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            int margin = (int) (16 * getResources().getDisplayMetrics().density);
            view.setPadding(edge.left + margin, edge.top, edge.right + margin, edge.bottom);
            return insets;
        });
        setContentView(content);
        text("AnovaHear M7", 24);
        status = text("Muted", 18);
        button("Mute", () -> halt(MANUAL));
        ScrollView scroll = new ScrollView(this);
        content.addView(scroll);
        content = new LinearLayout(this);
        content.setOrientation(LinearLayout.VERTICAL);
        scroll.addView(content);
        text("Companion simulation · local only", 16);
        button("Simulate remote status", this::remoteStatus);
        button("Simulate remote mute", () -> halt(REMOTE));
        button("Next demo caption", () -> {
            main.removeCallbacks(expire);
            routes.next(SystemClock.elapsedRealtime());
            expire.run();
            main.postDelayed(expire, 5000);
        });
        caption = text("", 20);
        text("Isolated bench only · no listeners", 18);
        button("Request microphone", () -> {
            if (!running) requestPermissions(new String[]{RECORD_AUDIO}, 1);
        });
        inventory = text("", 16);
        isolated = new CheckBox(this);
        isolated.setSaveEnabled(false);
        isolated.setText("Generated source, isolated load and independent mute verified");
        content.addView(isolated);
        button("Arm USB bench", () -> arm(routes.usb));
        button("Silent SCO probe", () -> arm(routes.sco));
        button("Silent LE probe", () -> arm(routes.ble));
        result = text("", 16);
    }

    @Override protected void onResume() {
        super.onResume();
        refresh();
        audio.registerAudioDeviceCallback(changes, main);
    }

    @Override protected void onPause() {
        halt(BACKGROUND);
        audio.unregisterAudioDeviceCallback(changes);
        super.onPause();
    }
}
