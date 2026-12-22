#!/bin/bash
# Stream the Mac's webcam into the UTM VM, so Veynor Hand can be tested in the VM.
#
#   bash mac/stream-webcam.sh            # FaceTime HD Camera, 640x480 @ 30 fps
#   CAMERA=1 bash mac/stream-webcam.sh   # another camera (list: ffmpeg -f avfoundation -list_devices true -i "")
#
# In the VM:  veynor-hand --camera http://192.168.64.1:8090/cam.mjpg
#
# It listens ONLY on the VM network address (192.168.64.1), not on your Wi-Fi or the internet.
# macOS asks once whether Terminal may use the camera; that choice is yours. The camera light is on
# while a viewer is connected. Stop with Ctrl+C. Needs ffmpeg (brew install ffmpeg).
set -u
CAMERA=${CAMERA:-0}
HOST=${HOST:-192.168.64.1}
PORT=${PORT:-8090}
SIZE=${SIZE:-640x480}
FPS=${FPS:-30}
command -v ffmpeg >/dev/null || { echo "ffmpeg is missing: brew install ffmpeg"; exit 1; }
if ! ifconfig | grep -q "inet $HOST "; then
  echo "$HOST is not on this Mac. Is the UTM VM running (shared network)?"; exit 1
fi
echo "Streaming camera $CAMERA at http://$HOST:$PORT/cam.mjpg (Ctrl+C to stop)"
trap 'echo; echo stopped; exit 0' INT TERM
while true; do
  # -listen 1 serves one viewer; when it disconnects, start again for the next one.
  # uyvy422 is the FaceTime camera's own format (avoids a conversion warning). A viewer
  # disconnecting ends ffmpeg with a "broken pipe"; that is expected, so errors are kept quiet.
  ffmpeg -hide_banner -loglevel fatal \
    -f avfoundation -pixel_format uyvy422 -framerate "$FPS" -video_size "$SIZE" -i "$CAMERA:none" \
    -vf "fps=$FPS" -c:v mjpeg -q:v 6 -f mpjpeg -listen 1 "http://$HOST:$PORT/cam.mjpg"
  echo "$(date +%H:%M:%S) viewer disconnected; waiting for the next one"
  sleep 0.5
done
