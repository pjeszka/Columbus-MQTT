# Columbus MQTT

Columbus MQTT is a Vue workspace backed by a Rust MQTT client. Save broker profiles, browse each connected broker's topic tree, inspect incoming payloads, and publish messages with QoS and retain settings.

## Run the demo

### Install on a server

With Git, Docker Engine, and Docker Compose installed, run:

```sh
git clone --branch deployment https://github.com/pjeszka/Columbus-MQTT.git
cd Columbus-MQTT
./install.sh
```

Enter an available port such as `8090` when prompted, or press Enter for `18088`. The script saves your port as `UI_PORT` in `.env` and runs `docker compose up -d --build --wait`. To set the port manually, add `UI_PORT=8090` to `.env` and run the same Compose command.

The UI listens on server loopback by default. From your computer, run `ssh -N -L 8090:127.0.0.1:8090 user@server` and open [http://127.0.0.1:8090/](http://127.0.0.1:8090/). To access the UI directly on a trusted network, add `UI_BIND_ADDRESS=0.0.0.0` to `.env` before starting Compose and open `http://<server-address>:8090/`. Anyone who can reach the UI can use its broker connections, so restrict the port to trusted clients.

### Run from an existing checkout

```sh
docker compose up -d --build --wait
```

Open [the local workspace](http://127.0.0.1:18088/). On the Acer, use [the Tailscale preview](http://100.125.162.2:18088/). The Dockge deployment uses `/srv/cezar/stacks/columbus-mqtt/compose.yaml`.

**Local Mosquitto** is created and connected on the first start. The separate publisher sends retained telemetry under `campus/#` every four seconds. Select `campus/greenhouse/temperature` to see live JSON. To try publishing, enter `campus/demo/hello`, enter a payload, and click **Publish**. The topic will appear in the tree. For another connection to the demo broker, use host `mqtt`, port `1883`, and leave authentication blank.

## Connection and data behavior

- Broker profiles use MQTT 3.1.1 over TCP or TLS. TLS uses the backend system's trusted certificate authorities. The broker host and port are resolved and reached from the Rust container.
- Each broker uses its own subscription filter. The default `#` receives regular topics. Use `$SYS/#` in a profile to inspect broker statistics. A topic appears when at least one message has arrived on it.
- Profiles and their connect/disconnect settings persist in the Compose volume. The workspace shares these profiles with everyone who can reach the UI. Saved broker passwords are stored in the backend volume in an owner-readable file. Keep the workspace behind trusted access controls.
- Message history is in memory. Each profile tracks up to 512 topics and retains the most recent 256 messages across those topics, with up to 60 shown per selected topic. Payload previews show up to 8 KiB and display binary data as Base64.
- The demo broker is reachable only from the Compose network. Compose publishes only the web app.
