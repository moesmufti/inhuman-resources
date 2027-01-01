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
film team studio 6 12 10 crop=496:232:1104:351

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
shot card --date 2026-06-10 --clock 14:30 --mouse 1224x465
part card card 630:310:970:285
shot batteries --date 2026-06-10 --clock 14:30 --mouse 1318x840
part batteries batteries 800:365:800:535
shot board --date 2026-06-10 --clock 14:30 --mouse 1180x810
part board board 520:365:838:535
part needs-you day 224:250:103:124
part interns day 404:318:428:26
part crowd day 496:232:1104:351
part done day 172:118:94:630
part failed day 112:172:342:579
part nap day 160:155:467:591
part break day 172:152:650:585
part cat day 112:86:141:506
# After a while: somebody waits too long, and a routine starts.
shot later --date 2026-06-10 --clock 14:30 --after 40
part waits later 224:240:94:113
part cuckoo later 86:108:803:30
part homes night 112:74:1085:100
# The linked machines: the mouse on one of them, and then the old MacBook at work, silent, and with its link ended.
shot machines --date 2026-06-10 --clock 14:30 --mouse 1008x828
half machines
shot silent --date 2026-06-10 --clock 14:30 --after 30
shot ended --date 2026-06-10 --clock 14:30 --after 50
part machines-linked day 256:130:842:760
part machines-silent silent 256:130:842:760
part machines-ended ended 256:130:842:760
rm -r "$tmp"
ls -l "$out"
