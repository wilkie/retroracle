# What a shell's arithmetic answers, at a few of its edges.
#
# A probe in miniature: known inputs, one record for each, the end marker
# last.

out=$1
record() { printf '%s\t%s\t%s\n' "$1" "$2" "$3" >> "$out"; }

record '#' '' 'add'
record add '2 3' "$((2 + 3))"
record add '-2 3' "$((-2 + 3))"

record '#' '' 'divide'
record divide '7 2' "$((7 / 2))"
record divide '-7 2' "$((-7 / 2))"
record remainder '-7 2' "$((-7 % 2))"

record '#end' '' 'ok'
