#!/bin/sh
# Starts the game and prints a link to send to friends.  ./play.sh stop  shuts it down.
cd "$(dirname "$0")" || exit 1
if [ "$1" = stop ]; then exec docker compose down; fi

[ -f .env ] || { echo "Create .env first: cp .env.example .env, then set POSTGRES_PASSWORD"; exit 1; }
docker compose up -d || exit 1

printf 'Waiting for the public link'
for _ in $(seq 60); do
  link=$(curl -s -m 3 http://localhost:3000/api/config | grep -o '"public_url":"[^"]*"' | cut -d'"' -f4)
  [ -n "$link" ] && break
  printf .
  sleep 1
done
echo
[ -n "$link" ] || { echo "No link yet. Check: docker compose logs link"; exit 1; }
echo "Friends:  $link"
echo "You:      http://localhost:3000"
echo "Stop:     ./play.sh stop"
