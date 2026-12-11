# Columbus MQTT

Columbus MQTT is a Vue workspace backed by a Rust MQTT client. Save broker profiles, browse each connected broker's topic tree, inspect incoming payloads, and publish messages with QoS and retain settings.

## Install

### Install on a server

With Git, Docker Engine, and Docker Compose installed, run:

```sh
git clone https://github.com/pjeszka/Columbus-MQTT.git
cd Columbus-MQTT
./install.sh
```

Enter an available port such as `8090` when prompted, or press Enter for `18088`. The script saves your port as `UI_PORT` in `.env` and runs `docker compose up -d --build --wait`. To set the port manually, add `UI_PORT=8090` to `.env` and run the same Compose command.

The UI listens on all IPv4 interfaces by default. From another computer, open `http://<server-address>:8090/`, replacing `8090` with the selected port. Anyone who can reach the UI can use its broker connections, so restrict the port to trusted clients.

For loopback-only access, set `UI_BIND_ADDRESS=127.0.0.1` in `.env` and rerun Compose. To reach that setup remotely, run `ssh -N -L 8090:127.0.0.1:8090 user@server` and open [http://127.0.0.1:8090/](http://127.0.0.1:8090/).

### Run from an existing checkout

```sh
docker compose up -d --build --wait
```

Open [http://127.0.0.1:18088/](http://127.0.0.1:18088/) or use the port configured in `.env`. The app starts on its own. Add your MQTT broker in the app to get started.

## Connection and data behavior

- Broker profiles use MQTT 3.1.1 over TCP or TLS. TLS uses the backend system's trusted certificate authorities. The broker host and port are resolved and reached from the Rust container.
- Each broker uses its own subscription filter. The default `#` receives regular topics. Use `$SYS/#` in a profile to inspect broker statistics. A topic appears when at least one message has arrived on it.
- Profiles and their connect/disconnect settings persist in the Compose volume. The workspace shares these profiles with everyone who can reach the UI. Saved broker passwords are stored in the backend volume in an owner-readable file. Keep the workspace behind trusted access controls.
- Message history is in memory. Each profile tracks up to 512 topics and keeps the latest 10 messages for each topic plus its most recent retained replay when available. History previews show up to 8 KiB and display binary data as Base64. Incoming MQTT packets can be up to 8 MiB. The inspector scrolls through the full JSON and lets you download larger payloads while they remain in the per-broker 96 MiB full-payload cache.
- Charts use a separate in-memory history of up to 30 minutes per topic, within a 16 MiB budget per broker. Charts can read numeric fields from JSON payloads up to 8 KiB and keep the latest arrival per topic per second. Use **Chart time range** to fit the recorded data, choose a rolling window, or enter custom dates.

## Demo

From the checkout, run:

```sh
./install-demo.sh
```

This starts a separate Compose project with the app, Mosquitto, and a sample publisher. Its port and broker profiles are separate from the standard installation. Choose a different port if the standard installation is already running. The demo broker is reachable only inside the demo Compose network.

**Local Mosquitto** is created and connected on the first start. The separate publisher sends retained telemetry under `campus/#` every four seconds. Select `campus/greenhouse/temperature` to see live JSON. To try publishing, enter `campus/demo/hello`, enter a payload, and click **Publish**. The topic will appear in the tree. For another connection to the demo broker, use host `mqtt`, port `1883`, and leave authentication blank.

To stop the demo while keeping its profiles, run:

```sh
docker compose --env-file .env.demo -p columbus-mqtt-demo -f compose.yaml -f compose.demo.yaml down
```

If an older installation started Mosquitto and the publisher under the standard project, stop those existing containers once with `docker compose -f compose.yaml -f compose.demo.yaml stop mqtt publisher`.
