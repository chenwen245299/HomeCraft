from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).parents[1]
sys.path.insert(0, str(ROOT/'tools'))
import configure_device


class ProvisioningTests(unittest.TestCase):
    def test_only_wifi_is_sent_to_the_board(self):
        self.assertEqual(set(configure_device.wifi_config('Home', 'password1', False)), {'wifi'})

    def test_open_network_drops_the_password(self):
        self.assertEqual(configure_device.wifi_config('Cafe', 'ignored', True)['wifi']['password'], '')

    def test_invalid_ssid_fails(self):
        with self.assertRaises(ValueError):
            configure_device.wifi_config('', '', True)
        with self.assertRaises(ValueError):
            configure_device.wifi_config('x'*33, '', True)

    def test_account_tools_are_gone(self):
        self.assertFalse((ROOT/'tools'/'authorize_device.py').exists())


if __name__ == '__main__':
    unittest.main()
