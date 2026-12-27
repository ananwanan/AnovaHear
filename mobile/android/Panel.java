package org.anovahear.bench;

import static android.media.AudioDeviceInfo.*;

// UI-only state. Port IDs and addresses never leave this inventory or enter reports.
final class Panel {
    static final class Pair {
        private int sources, sinks;
        private String first;
        private boolean match = true;
        int input, output;

        private void add(int id, boolean source, boolean sink, String address) {
            if (first == null) first = address;
            if (id <= 0 || address == null || address.isEmpty() || !address.equals(first)) {
                match = false;
            }
            if (source) {
                sources++;
                input = id;
            }
            if (sink) {
                sinks++;
                output = id;
            }
        }

        boolean ready() {
            return match && sources == 1 && sinks == 1 && input != output;
        }

        String status() {
            if (ready()) return "pair found";
            return sources + " in, " + sinks + " out, unavailable or ambiguous";
        }
    }

    final Pair usb = new Pair(), sco = new Pair(), ble = new Pair();
    int a2dp;
    private int sample;
    private long expires;

    void add(int type, int id, boolean source, boolean sink, String address) {
        switch (type) {
            case TYPE_USB_DEVICE: usb.add(id, source, sink, address); break;
            case TYPE_BLUETOOTH_SCO: sco.add(id, source, sink, address); break;
            case TYPE_BLE_HEADSET: ble.add(id, source, sink, address); break;
            case TYPE_BLUETOOTH_A2DP: if (sink) a2dp++; break;
            default: break;
        }
    }

    String inventory() {
        return "USB: " + usb.status() + "\nSCO: " + sco.status() + "\nLE: " + ble.status()
                + "\nA2DP outputs: " + a2dp + " (companion only)";
    }

    void next(long now) {
        sample = sample % 2 + 1;
        expires = now + 5000;
    }

    String caption(long now) {
        return now < expires ? "Sample " + sample : "";
    }

    void clear() {
        sample = 0;
        expires = 0;
    }

    static String remoteStatus(boolean active) {
        return active ? "Remote status: session active" : "Remote status: muted";
    }
}
