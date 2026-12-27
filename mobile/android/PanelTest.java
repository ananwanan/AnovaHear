package org.anovahear.bench;

import static android.media.AudioDeviceInfo.*;

// Plain JVM. Android device type constants are inlined by javac.
public final class PanelTest {
    private static void check(boolean pass) {
        if (!pass) throw new AssertionError();
    }

    public static void main(String[] args) {
        Panel p = new Panel();
        p.add(TYPE_USB_HEADSET, 1, true, true, "one");
        p.add(TYPE_BUILTIN_SPEAKER, 2, false, true, "one");
        p.add(TYPE_BLUETOOTH_A2DP, 3, false, true, "one");
        check(!p.usb.ready() && !p.sco.ready() && !p.ble.ready() && p.a2dp == 1);
        p.add(TYPE_USB_DEVICE, 4, true, false, "one");
        check(!p.usb.ready());
        p.add(TYPE_USB_DEVICE, 5, false, true, "one");
        check(p.usb.ready() && p.usb.input == 4 && p.usb.output == 5);
        p.add(TYPE_USB_DEVICE, 6, false, true, "one");
        check(!p.usb.ready());
        p.add(TYPE_BLUETOOTH_SCO, 7, false, true, "two");
        p.add(TYPE_BLE_HEADSET, 8, true, false, "two");
        check(!p.sco.ready() && !p.ble.ready());
        p.add(TYPE_BLUETOOTH_SCO, 9, true, false, "two");
        p.add(TYPE_BLE_HEADSET, 10, false, true, "two");
        check(p.sco.ready() && p.ble.ready());
        check(!p.inventory().contains("one") && !p.inventory().contains("two"));
        for (String missing : new String[]{"", null, "different"}) {
            Panel q = new Panel();
            q.add(TYPE_USB_DEVICE, 11, true, false, "one");
            q.add(TYPE_USB_DEVICE, 12, false, true, missing);
            check(!q.usb.ready());
        }
        check(p.caption(0).isEmpty());
        p.next(100);
        check(p.caption(101).equals("Sample 1"));
        p.next(120);
        check(p.caption(5119).equals("Sample 2") && p.caption(5120).isEmpty());
        p.next(5200);
        p.clear();
        check(p.caption(5201).isEmpty());
        check(Panel.remoteStatus(false).equals("Remote status: muted"));
        check(Panel.remoteStatus(true).equals("Remote status: session active"));
        System.out.println("M7 Android route rejection, caption lifetime and status passed");
    }
}
