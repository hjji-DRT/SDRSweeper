package com.sdrsweeper.app;

import android.app.NativeActivity;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.hardware.usb.UsbDevice;
import android.hardware.usb.UsbDeviceConnection;
import android.hardware.usb.UsbManager;
import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.WindowInsets;
import java.util.HashMap;

public class MainActivity extends NativeActivity {
    private static final String ACTION_USB_PERMISSION = "com.sdrsweeper.app.USB_PERMISSION";
    private static final int HACKRF_VID = 0x1d50;

    static {
        System.loadLibrary("sdr_sweeper");
    }

    public static native void nativeSetHackRfFd(int fd);
    public static native void nativeClearHackRfFd();
    public static native void nativeSetSafeInsets(int left, int top, int right, int bottom);

    private UsbManager usbManager;
    private UsbDeviceConnection usbConnection;
    private boolean receiverRegistered = false;

    private final BroadcastReceiver usbReceiver = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            String action = intent.getAction();
            if (ACTION_USB_PERMISSION.equals(action)) {
                UsbDevice device = intent.getParcelableExtra(UsbManager.EXTRA_DEVICE);
                if (intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false) && device != null) {
                    openHackRf(device);
                }
            } else if (UsbManager.ACTION_USB_DEVICE_ATTACHED.equals(action)) {
                UsbDevice device = intent.getParcelableExtra(UsbManager.EXTRA_DEVICE);
                if (device != null && isHackRf(device)) {
                    requestOrOpenHackRf(device);
                }
            } else if (UsbManager.ACTION_USB_DEVICE_DETACHED.equals(action)) {
                UsbDevice device = intent.getParcelableExtra(UsbManager.EXTRA_DEVICE);
                if (device != null && isHackRf(device)) {
                    closeHackRf();
                }
            }
        }
    };

    private static boolean isHackRf(UsbDevice device) {
        if (device.getVendorId() != HACKRF_VID) {
            return false;
        }
        int pid = device.getProductId();
        return pid == 0x6089 || pid == 0x604b || pid == 0xcc15;
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        usbManager = (UsbManager) getSystemService(Context.USB_SERVICE);

        View decor = getWindow().getDecorView();
        decor.setOnApplyWindowInsetsListener((v, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets sys = insets.getInsets(
                    WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout()
                );
                nativeSetSafeInsets(sys.left, sys.top, sys.right, sys.bottom);
            } else {
                nativeSetSafeInsets(
                    insets.getSystemWindowInsetLeft(),
                    insets.getSystemWindowInsetTop(),
                    insets.getSystemWindowInsetRight(),
                    insets.getSystemWindowInsetBottom()
                );
            }
            return insets;
        });
        decor.requestApplyInsets();

        IntentFilter filter = new IntentFilter();
        filter.addAction(ACTION_USB_PERMISSION);
        filter.addAction(UsbManager.ACTION_USB_DEVICE_ATTACHED);
        filter.addAction(UsbManager.ACTION_USB_DEVICE_DETACHED);

        if (Build.VERSION.SDK_INT >= 33) {
            registerReceiver(usbReceiver, filter, Context.RECEIVER_NOT_EXPORTED);
        } else {
            registerReceiver(usbReceiver, filter);
        }
        receiverRegistered = true;

        scanConnectedHackRf();
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (usbConnection == null) {
            scanConnectedHackRf();
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        scanConnectedHackRf();
    }

    @Override
    protected void onDestroy() {
        closeHackRf();
        if (receiverRegistered) {
            unregisterReceiver(usbReceiver);
            receiverRegistered = false;
        }
        super.onDestroy();
    }

    private void scanConnectedHackRf() {
        if (usbManager == null) {
            return;
        }
        HashMap<String, UsbDevice> devices = usbManager.getDeviceList();
        for (UsbDevice dev : devices.values()) {
            if (isHackRf(dev)) {
                requestOrOpenHackRf(dev);
                return;
            }
        }
    }

    private void requestOrOpenHackRf(UsbDevice device) {
        if (usbManager == null) {
            return;
        }
        if (usbManager.hasPermission(device)) {
            openHackRf(device);
        } else {
            Intent permIntent = new Intent(ACTION_USB_PERMISSION);
            permIntent.setPackage(getPackageName());
            int flags = Build.VERSION.SDK_INT >= 31
                ? PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE
                : PendingIntent.FLAG_UPDATE_CURRENT;
            PendingIntent pi = PendingIntent.getBroadcast(this, 0, permIntent, flags);
            usbManager.requestPermission(device, pi);
        }
    }

    private synchronized void openHackRf(UsbDevice device) {
        if (usbManager == null) {
            return;
        }
        closeHackRf();
        UsbDeviceConnection conn = usbManager.openDevice(device);
        if (conn != null) {
            usbConnection = conn;
            nativeSetHackRfFd(conn.getFileDescriptor());
        }
    }

    private synchronized void closeHackRf() {
        nativeClearHackRfFd();
        if (usbConnection != null) {
            try {
                usbConnection.close();
            } catch (Exception ignored) {
            }
            usbConnection = null;
        }
    }
}
