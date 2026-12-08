#!/bin/sh
# Make the pictures of README.md again, from the made-up agents. Needs ffmpeg.
set -eu
cd "$(dirname "$0")"
command -v ffmpeg >/dev/null || { echo "pictures.sh needs ffmpeg" >&2; exit 1; }
cargo build --release
bin=target/release/inhuman-resources
out=assets/readme
tmp="$(mktemp -d)"
rm -rf "$out"
mkdir -p "$out"

# One picture of the office: a name, and then the options.
shot() {
  name="$1"
  shift
  "$bin" --demo --shot "$tmp/$name.png" --size 1600x900 --after 9 "$@"
}
# The full picture at half the size, and a part of it at the full size (width:height:left:top).
half() { ffmpeg -loglevel error -y -i "$tmp/$1.png" -vf "scale=iw/2:ih/2:flags=neighbor" "$out/$1.png"; }
part() { ffmpeg -loglevel error -y -i "$tmp/$2.png" -vf "crop=$3" "$out/$1.png"; }

# The film: 12 seconds of a day in June.
i=0
while [ $i -lt 96 ]; do
  after=$(echo "27 + $i / 8" | bc -l)
  "$bin" --demo --shot "$tmp/film$(printf %03d $i).png" --size 1600x900 --after "$after" --date 2026-06-10 --clock 14:30
  i=$((i + 1))
done
ffmpeg -loglevel error -y -framerate 8 -i "$tmp/film%03d.png" -loop 0 -vf \
  "scale=800:450:flags=neighbor,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
  "$out/office.gif"

# The day.
shot day --date 2026-06-10 --clock 14:30
shot dusk --date 2027-03-20 --clock 18:30
shot night --date 2027-03-20 --clock 22:30
# The year.
shot spring --date 2027-04-10 --clock 11:00
shot easter --date 2027-03-28 --clock 10:30
shot kingsday --date 2027-04-27 --clock 13:00
shot halloween --date 2026-10-30 --clock 19:30
shot winter --date 2027-01-20 --clock 16:30
shot christmas --date 2026-12-20 --clock 16:15
shot newyear --date 2026-12-31 --clock 23:50
shot valentine --date 2027-02-14 --clock 12:00
for name in day dusk night spring easter kingsday halloween winter christmas newyear valentine; do
  half $name
done

# Who is who.
shot card --date 2026-06-10 --clock 14:30 --mouse 1030x270
part card card 760:330:660:15
part needs-you day 250:225:175:125
part interns day 330:320:860:25
part crowd day 420:300:120:340
part done day 190:170:130:725
part failed day 150:190:435:695
part nap day 170:170:600:725
part break day 200:215:870:680
part cat day 170:130:180:590
rm -r "$tmp"
ls -l "$out"
