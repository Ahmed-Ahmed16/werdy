#!/usr/bin/env bash
# Starts the APK cold and saves frames and a video of the start splash.
set -u
mkdir -p shots
adb install -r "$APK" || exit 1
pkg=$(adb shell pm list packages | tr -d '\r' | grep -i werdy | head -n 1 | cut -d: -f2)
echo "package: $pkg"
adb shell settings put global window_animation_scale 1
adb shell settings put global transition_animation_scale 1
run() {
  name=$1
  adb shell am force-stop "$pkg"
  sleep 2
  adb shell rm -f /sdcard/splash.mp4
  adb shell screenrecord --time-limit 9 /sdcard/splash.mp4 &
  rec=$!
  sleep 1
  adb shell monkey -p "$pkg" -c android.intent.category.LAUNCHER 1 >/dev/null
  for i in $(seq -w 1 16); do
    adb exec-out screencap -p > "shots/$name-$i.png"
    sleep 0.15
  done
  wait $rec
  adb pull /sdcard/splash.mp4 "shots/$name.mp4"
}
adb shell cmd uimode night no
run light-first
# The first start saved the look; the second start reads it.
run light-again
adb shell cmd uimode night yes
sleep 2
run dark
adb shell cmd uimode night no
adb logcat -d > shots/logcat.txt
ls -la shots
