#!/usr/bin/env bash
# Build and deploy to Stellar testnet, then write web/src/deployment.json.
# Uses a throwaway testnet key named headstart-deployer. Play money and its
# faucet are created on the first run and reused after that.
set -euo pipefail
cd "$(dirname "$0")/.."
KEY=headstart-deployer
NET=(--network testnet)
OUT=target/wasm32v1-none/release
CONF=web/src/deployment.json
conf() { sed -n "s/.*\"$1\": \"\(.*\)\".*/\1/p" $CONF; }

stellar contract build
stellar keys address $KEY >/dev/null 2>&1 || stellar keys generate $KEY "${NET[@]}" --fund
ISSUER=$(stellar keys address $KEY)

if [ -f $CONF ] && [ "$(conf issuer)" = "$ISSUER" ]; then
  TOKEN=$(conf token)
  FAUCET=$(conf faucet)
else
  TOKEN=$(stellar contract asset deploy --asset "PLAY:$ISSUER" --source $KEY "${NET[@]}")
  FAUCET=$(stellar contract deploy --wasm $OUT/faucet.wasm --source $KEY "${NET[@]}" -- --token "$TOKEN")
  # From now on only the faucet can make play money.
  stellar contract invoke --id "$TOKEN" --source $KEY "${NET[@]}" -- set_admin --new_admin "$FAUCET"
fi
APP=$(stellar contract deploy --wasm $OUT/headstart.wasm --source $KEY "${NET[@]}")

mkdir -p web/src
cat > $CONF <<EOF
{
  "network": "testnet",
  "app": "$APP",
  "faucet": "$FAUCET",
  "token": "$TOKEN",
  "issuer": "$ISSUER",
  "wasmSha256": "$(shasum -a 256 $OUT/headstart.wasm | cut -d' ' -f1)"
}
EOF
cat $CONF
