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
  echo "$(printf %03d $i) $(awk -v i="$i" 'BEGIN { print 27 + i / 8 }')"
  i=$((i + 1))
done | xargs -P 6 -L 1 sh -c '"$0" --demo --shot "$1/film$2.png" --size 1600x900 --after "$3" --date 2026-06-10 --clock 14:30' "$bin" "$tmp"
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
shot sinterklaas --date 2026-12-05 --clock 14:00
shot drinks --date 2027-06-11 --clock 17:00
for name in day dusk night spring easter kingsday halloween winter christmas newyear valentine sinterklaas drinks; do
  half $name
done

# Who is who.
shot card --date 2026-06-10 --clock 14:30 --mouse 726x220
part card card 680:305:430:5
shot batteries --date 2026-06-10 --clock 14:30 --mouse 1390x835
part batteries batteries 700:308:900:580
shot board --date 2026-06-10 --clock 14:30 --mouse 1240x830
part board board 500:310:1060:575
part needs-you day 235:210:100:100
part interns day 310:275:555:30
part crowd day 500:250:1100:325
part done day 162:142:94:590
part failed day 136:150:322:577
part nap day 152:144:448:585
part break day 180:164:654:560
part cat day 142:81:114:515
# After a while: somebody waits too long, and a routine starts.
shot later --date 2026-06-10 --clock 14:30 --after 40
part waits later 235:210:100:100
part cuckoo later 100:120:796:20
part homes night 146:100:143:26
rm -r "$tmp"
ls -l "$out"
