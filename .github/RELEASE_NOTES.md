## PBSGui 0.4.0-cs.rc.41

- Close the relay configuration and staging connections cleanly after sending the reply. This prevents Windows error 10054 from discarding the reply while the relay still appears connected.

Upgrade the controller while jobs and transfers are idle, then update the SQL-host relays to RC41. You can install the service-only package locally if the relay update cannot start. Leave enrollment and staging blank during a local upgrade to keep the saved settings. After the relay reconnects, open **Configure** to verify that it responds.

[Relay update and recovery guide](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Relay-Updates)
