# adb and scrcpy

Checked against adb 37.0.3 and scrcpy 5.2, and scrcpy's source at 3.0, 3.3, 4.0, 5.0 and 5.2.
Not yet checked: anything marked (phone), which needs a real device.

## adb

- The server on 127.0.0.1:5037 answers `host:devices-l`, `host:track-devices-l` (pushes the
  whole list on each change), `host:mdns:services`, `host:track-mdns-services`,
  `host:connect:<address>` and `host:pair:<code>:<address>`. A request is its length as four hex
  digits, then the text. The reply is `OKAY` or `FAIL`.
- `host:connect` answers `OKAY` also when it failed: the text says so.
- Pairing answers `Successfully paired to <address> [guid=adb-<serial>-<random>]`. adb then
  connects by itself.
- `adb pair --qr` works through a pipe. It prints the code as half blocks, two rows of modules to
  a line, inside colour codes, then waits. Older adb does not have it.
- After pairing, the phone checks the Mac's key over TLS. adb does not check the phone's
  certificate, so someone on the same network could stand in for the phone.
- `adb tcpip` is the old plain port. `service.adb.tls.port` names the phone's TLS port, which is
  how Canopy tells them apart. (phone)
- `settings put global adb_enabled 0` and `adb_wifi_enabled 0` turn debugging off. The connection
  drops as the phone obeys, so the one in use goes last. (phone)

## scrcpy

- Each video packet has a 12 byte header: flags and time, then the length. The config flag is bit
  63 up to version 3 and bit 62 from version 4, which uses bit 63 for a session packet.
- `send_codec_meta` became `send_stream_meta` in version 4.
- Control messages used: 0 key, 1 text, 2 touch, 10 display power, 11 rotate, 17 reset video. Same
  numbers in 3.0 and 5.2.
- scrcpy's cleanup process puts back stay awake, show touches and the display, then deletes the
  server file. The file must stay until then.
