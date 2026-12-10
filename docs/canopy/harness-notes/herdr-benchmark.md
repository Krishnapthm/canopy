# Herdr benchmark isolation

The installed `herdr --version` reports `herdr 0.9.3`. Its `--help` documents `--session <name>` as using or creating a named persistent session and `HERDR_CONFIG_PATH` as overriding its configuration file. `herdr session --help` lists `list`, `attach`, `stop`, and `delete`; `herdr session list --help` documents `--json`. `herdr session stop --help` and `herdr session delete --help` take a session name.

These help texts do not establish the JSON response shape, atomic ownership of a new session, how to isolate session state and sockets, or the lifecycle of a server created by the client. No session command or app was run. The comparison remains disabled until those properties are verified in a safe isolated environment; a check for an existing name alone cannot prove ownership if another process creates that name between the check and launch.
