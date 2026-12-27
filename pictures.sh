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
half() { ffmpeg -loglevel error -y -i "$tmp/$1.png" -vf "scale=iw/2:ih/2:flags=area" "$out/$1.png"; }
part() { ffmpeg -loglevel error -y -i "$tmp/$2.png" -vf "crop=$3" "$out/$1.png"; }

# A film of a day in June: name, style, first second, seconds, pictures per second, and what to do with each picture.
film() {
  mkdir "$tmp/$1"
  i=0
  while [ $i -lt $(($4 * $5)) ]; do
    echo "$(printf %03d $i) $(awk -v i="$i" -v from="$3" -v rate="$5" 'BEGIN { print from + i / rate }')"
    i=$((i + 1))
  done | xargs -P 6 -L 1 sh -c '"$0" --demo --shot "$1/$3.png" --style "$2" --size 1600x900 --after "$4" --date 2026-06-10 --clock 14:30' \
    "$bin" "$tmp/$1" "$2"
  ffmpeg -loglevel error -y -framerate "$5" -i "$tmp/$1/%03d.png" -loop 0 -vf \
    "$6,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
    "$out/$1.gif"
}
film office studio 27 12 8 scale=800:450:flags=area
# One pixel of the art of the pixel style is a square, so it stays sharp.
film pixel pixel 27 12 8 scale=800:450:flags=neighbor
film station station 27 12 8 scale=800:450:flags=area
# A large team at its desks, from close by.
film team studio 6 12 10 crop=590:270:1005:418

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

# The space station in the dark.
shot station-night --style station --date 2026-06-10 --clock 23:30
half station-night

# Who is who.
shot card --date 2026-06-10 --clock 14:30 --mouse 1144x545
part card card 740:345:845:355
shot batteries --date 2026-06-10 --clock 14:30 --mouse 1312x825
part batteries batteries 800:365:800:520
shot board --date 2026-06-10 --clock 14:30 --mouse 1110x785
part board board 480:365:860:525
part needs-you day 260:290:120:145
part interns day 470:370:500:30
part crowd day 590:270:1005:418
part done day 200:155:110:735
part failed day 130:205:385:675
part nap day 185:180:530:690
part break day 200:200:735:682
part cat day 130:100:165:600
# After a while: somebody waits too long, and a routine starts.
shot later --date 2026-06-10 --clock 14:30 --after 40
part waits later 260:240:110:120
part cuckoo later 100:125:796:24
part homes night 130:85:1470:132
rm -r "$tmp"
ls -l "$out"
