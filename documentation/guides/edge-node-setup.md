# Running an Always-On Edge Node for Requests & Offers

An Edge Node is a dedicated, always-on peer that holds a copy of the DHT data, so other peers can sync when nobody else is online.
This guide sets one up with the [Holo Edge Node](https://github.com/holo-host/edgenode) Docker container.

An edge node serves the desktop network: the same network seed, bootstrap and relay as the desktop app of the same release.
Each release from `v0.6.0-alpha.2` attaches an `edge-node-config.json` that carries those values, so there is nothing to type by hand.

## Prerequisites

- A machine running Linux (a spare PC, NUC, server or HomeStation)
- Docker installed and running
- An internet connection that reaches the bootstrap and relay server named in the release's config
- [GitHub CLI](https://cli.github.com/) (`gh`) and `jq`

## Step 1: Start the Edge Node container

The image must run the same Holochain line as the release (`holochainVersion` in its `release-manifest.json`).
On 2 January 2027 every image published on `ghcr.io/holo-host/edgenode`, `latest` included, runs Holochain 0.6 or older and cannot install a 0.7 release.
The Edge Node repository is on 0.7, so build the image from it:

```bash
git clone https://github.com/Holo-Host/edgenode.git
./edgenode/docker/build-images.sh local-edgenode

docker run --name requests-and-offers-edgenode -dit \
  -v $(pwd)/holo-data:/data \
  local-edgenode

docker exec requests-and-offers-edgenode holochain --version
```

Once a 0.7 image is published, use it in place of `local-edgenode`.
A `holo-data` folder written by a 0.6 image cannot be reused: start from an empty one.

## Step 2: Download the release files

From the latest release:

```bash
gh release download \
  --repo happenings-community/requests-and-offers \
  --pattern requests_and_offers.happ \
  --pattern edge-node-config.json \
  --pattern release-manifest.json
```

Point the config at the hApp file you downloaded, which is also where `health-check.sh` looks for it, then copy both into the container:

```bash
jq '.app.happUrl = "file:///home/nonroot/requests_and_offers.happ"' edge-node-config.json > ro_config.json

docker cp requests_and_offers.happ requests-and-offers-edgenode:/home/nonroot/requests_and_offers.happ
docker cp ro_config.json requests-and-offers-edgenode:/home/nonroot/ro_config.json
```

To build the config by hand instead, start from [`edge-node/happ-config.json`](../../edge-node/happ-config.json).

## Step 3: Install and verify

```bash
docker exec -it requests-and-offers-edgenode su - nonroot
install_happ /home/nonroot/ro_config.json
list_happs
```

`list_happs` shows the app as enabled, with the DNA hash of each cell.
Compare them with `desktop.installedDnaHashes` in `release-manifest.json`: a different hash means the node is on another network than the desktop app.

`install_happ` applies the network seed, not the bootstrap and relay URLs: the conductor takes those from `/etc/holochain/conductor-config.yaml` in the container.
Check that they name the same servers as `desktop.bootstrapUrl` and `desktop.relayUrl` in `release-manifest.json`; for `v0.6.0-alpha.2` the image's defaults do.

## Step 4: Check network connectivity

Exit the container and run from the host:

```bash
docker exec requests-and-offers-edgenode \
  hc client call -p 4444 dump-network-stats
```

With another peer online, you should see connections whose `send_message_count` and `recv_message_count` increase.

[`edge-node/health-check.sh`](../../edge-node/health-check.sh) runs the same checks, and with `--manifest release-manifest.json` also checks the hApp file and the network seed against the release.

## Upgrading

A release whose title ends in `(new network)` does not join the previous network, so its nodes must be reinstalled.

1. Uninstall the old app:
   ```bash
   docker exec -it requests-and-offers-edgenode su - nonroot
   list_happs  # copy the installed_app_id
   uninstall_happ "<installed_app_id>"
   ```
2. Repeat Steps 2 and 3 with the new release.

## Troubleshooting

**No peers in `dump-network-stats`:**

- Check that the bootstrap and relay URLs in the container's `/etc/holochain/conductor-config.yaml` are the release's, and that the machine reaches them.
- Compare the DNA hashes from `list_happs` with `release-manifest.json`.
- Check that the network seed in `ro_config.json` is the release's `desktop.networkSeed`.

**Container keeps restarting:**

- Check the logs: `docker logs requests-and-offers-edgenode --tail 50`
