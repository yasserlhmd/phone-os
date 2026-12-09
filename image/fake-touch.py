#!/usr/bin/env python3
"""Pretend to be a finger on the touchscreen, for automated tests.

Creates a virtual touchscreen with the kernel's uinput feature, then plays a
tap or a swipe on it. Needs root (to open /dev/uinput). Standard library only,
so it runs on the phone image as is.

Usage:
  fake-touch.py WIDTH HEIGHT tap X Y
  fake-touch.py WIDTH HEIGHT swipe X1 Y1 X2 Y2
  fake-touch.py WIDTH HEIGHT type DIGITS     (a fake keyboard types the digits, then Enter)
Coordinates are screen pixels; WIDTH and HEIGHT are the screen size.
"""

import fcntl
import os
import struct
import sys
import time

# From linux/input-event-codes.h and linux/uinput.h
EV_SYN, EV_KEY, EV_ABS = 0, 1, 3
SYN_REPORT = 0
BTN_TOUCH = 0x14A
ABS_X, ABS_Y = 0x00, 0x01
ABS_MT_SLOT, ABS_MT_POSITION_X, ABS_MT_POSITION_Y, ABS_MT_TRACKING_ID = 0x2F, 0x35, 0x36, 0x39
INPUT_PROP_DIRECT = 0x01
BUS_VIRTUAL = 0x06


def _iow(nr, size):
    return (1 << 30) | (size << 16) | (ord("U") << 8) | nr


UI_SET_EVBIT = _iow(100, 4)
UI_SET_KEYBIT = _iow(101, 4)
UI_SET_ABSBIT = _iow(103, 4)
UI_SET_PROPBIT = _iow(110, 4)
UI_DEV_SETUP = _iow(3, 92)  # struct uinput_setup
UI_ABS_SETUP = _iow(4, 28)  # struct uinput_abs_setup
UI_DEV_CREATE = 0x5501
UI_DEV_DESTROY = 0x5502


class Touchscreen:
    def __init__(self, width, height):
        self.fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
        fcntl.ioctl(self.fd, UI_SET_EVBIT, EV_KEY)
        fcntl.ioctl(self.fd, UI_SET_KEYBIT, BTN_TOUCH)
        fcntl.ioctl(self.fd, UI_SET_EVBIT, EV_ABS)
        fcntl.ioctl(self.fd, UI_SET_PROPBIT, INPUT_PROP_DIRECT)
        axes = [
            (ABS_X, width - 1),
            (ABS_Y, height - 1),
            (ABS_MT_SLOT, 9),
            (ABS_MT_POSITION_X, width - 1),
            (ABS_MT_POSITION_Y, height - 1),
            (ABS_MT_TRACKING_ID, 65535),
        ]
        for code, maximum in axes:
            fcntl.ioctl(self.fd, UI_SET_ABSBIT, code)
            # code, padding, then input_absinfo: value, min, max, fuzz, flat, resolution
            res = 10 if code not in (ABS_MT_SLOT, ABS_MT_TRACKING_ID) else 0
            fcntl.ioctl(self.fd, UI_ABS_SETUP, struct.pack("HHiiiiii", code, 0, 0, 0, maximum, 0, 0, res))
        name = b"phone-os fake touchscreen"
        setup = struct.pack("HHHH80sI", BUS_VIRTUAL, 0x1209, 0x0001, 1, name, 0)
        fcntl.ioctl(self.fd, UI_DEV_SETUP, setup)
        fcntl.ioctl(self.fd, UI_DEV_CREATE)
        self.tracking = 1
        # Give udev and the screen manager time to notice the new device.
        time.sleep(2)

    def _emit(self, etype, code, value):
        now = time.time()
        sec = int(now)
        usec = int((now - sec) * 1_000_000)
        os.write(self.fd, struct.pack("llHHi", sec, usec, etype, code, value))

    def _sync(self):
        self._emit(EV_SYN, SYN_REPORT, 0)

    def _pos(self, x, y):
        self._emit(EV_ABS, ABS_MT_POSITION_X, int(x))
        self._emit(EV_ABS, ABS_MT_POSITION_Y, int(y))
        self._emit(EV_ABS, ABS_X, int(x))
        self._emit(EV_ABS, ABS_Y, int(y))

    def down(self, x, y):
        self._emit(EV_ABS, ABS_MT_SLOT, 0)
        self._emit(EV_ABS, ABS_MT_TRACKING_ID, self.tracking)
        self.tracking += 1
        self._pos(x, y)
        self._emit(EV_KEY, BTN_TOUCH, 1)
        self._sync()

    def move(self, x, y):
        self._pos(x, y)
        self._sync()

    def up(self):
        self._emit(EV_ABS, ABS_MT_TRACKING_ID, -1)
        self._emit(EV_KEY, BTN_TOUCH, 0)
        self._sync()

    def close(self):
        time.sleep(0.5)
        fcntl.ioctl(self.fd, UI_DEV_DESTROY)
        os.close(self.fd)


# Key codes for 1..9, 0 and Enter (linux/input-event-codes.h).
KEY_CODES = {str(d): 1 + d for d in range(1, 10)} | {"0": 11}
KEY_ENTER = 28


class Keyboard:
    def __init__(self):
        self.fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
        fcntl.ioctl(self.fd, UI_SET_EVBIT, EV_KEY)
        for code in list(KEY_CODES.values()) + [KEY_ENTER]:
            fcntl.ioctl(self.fd, UI_SET_KEYBIT, code)
        setup = struct.pack("HHHH80sI", BUS_VIRTUAL, 0x1209, 0x0002, 1, b"phone-os fake keyboard", 0)
        fcntl.ioctl(self.fd, UI_DEV_SETUP, setup)
        fcntl.ioctl(self.fd, UI_DEV_CREATE)
        time.sleep(2)

    def key(self, code):
        for value in (1, 0):
            now = time.time()
            sec = int(now)
            usec = int((now - sec) * 1_000_000)
            os.write(self.fd, struct.pack("llHHi", sec, usec, EV_KEY, code, value))
            os.write(self.fd, struct.pack("llHHi", sec, usec, EV_SYN, SYN_REPORT, 0))
            time.sleep(0.05)

    def close(self):
        time.sleep(0.5)
        fcntl.ioctl(self.fd, UI_DEV_DESTROY)
        os.close(self.fd)


def type_digits(text):
    kb = Keyboard()
    try:
        for ch in text:
            kb.key(KEY_CODES[ch])
        kb.key(KEY_ENTER)
    finally:
        kb.close()
    print("done: typed", len(text), "digits and Enter")
    return 0


def main(argv):
    if len(argv) == 5 and argv[3] == "type" and argv[4].isdigit():
        return type_digits(argv[4])
    if len(argv) < 5:
        print(__doc__, file=sys.stderr)
        return 2
    width, height, action = int(argv[1]), int(argv[2]), argv[3]
    nums = [float(a) for a in argv[4:]]
    ts = Touchscreen(width, height)
    try:
        if action == "tap" and len(nums) == 2:
            ts.down(*nums)
            time.sleep(0.08)
            ts.up()
        elif action == "swipe" and len(nums) == 4:
            x1, y1, x2, y2 = nums
            ts.down(x1, y1)
            steps = 12
            for i in range(1, steps + 1):
                time.sleep(0.015)
                ts.move(x1 + (x2 - x1) * i / steps, y1 + (y2 - y1) * i / steps)
            ts.up()
        else:
            print(__doc__, file=sys.stderr)
            return 2
    finally:
        ts.close()
    print("done:", action, *argv[4:])
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
