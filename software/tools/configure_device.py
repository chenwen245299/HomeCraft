#!/usr/bin/env python3
"""One-time USB Wi-Fi setup for the 3.7in board; exits after saving.

The board no longer stores account credentials: HomeCraft reads usage on the Mac and syncs
the results over BLE, so only Wi-Fi settings are sent here.
"""
import argparse
import getpass
import json
import time
from codex_bridge import UsbLink, DeviceMessages, find_port

CONFIG_JSON_MAX = 1024  # Matches the firmware's limit.


def wifi_config(ssid, password, open_network):
    if not ssid or len(ssid.encode()) > 32:
        raise ValueError('Wi-Fi 名称为空或超过 32 字节')
    return {'wifi': {'ssid': ssid, 'password': '' if open_network else password, 'open_network': open_network}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--port')
    parser.add_argument('--ssid', required=True, help='Wi-Fi 名称；密码通过隐藏输入提供')
    parser.add_argument('--open-network', action='store_true')
    args = parser.parse_args()
    password = '' if args.open_network else getpass.getpass('Wi-Fi 密码：')
    body = json.dumps(wifi_config(args.ssid, password, args.open_network), ensure_ascii=True, separators=(',', ':')).encode('ascii')
    if len(body) > CONFIG_JSON_MAX:
        parser.error('配置过大')
    link = UsbLink(find_port(args.port))
    messages = DeviceMessages()
    try:
        link.drain()
        link.send(b'EPAPER_CONFIG '+body+b'\n')
        deadline = time.monotonic()+30
        while time.monotonic()<deadline:
            for line in messages.feed(link.drain()):
                if line.startswith('EPAPER_CONFIG_ACK '):
                    code = int(line.split()[-1])
                    if code:
                        print('设备没有保存配置。请在网络设置页三击 BOOT 打开配网窗口，再重试。错误码：'+str(code))
                        return 1
                    print('Wi-Fi 配置已保存到开发板。')
                    return 0
            time.sleep(.05)
        print('未收到保存回执，请检查 USB 连接和配网窗口。')
        return 1
    finally:
        link.close()


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, IndexError) as error:
        # Do not echo the Wi-Fi password or device output.
        print('配置未完成：'+type(error).__name__)
