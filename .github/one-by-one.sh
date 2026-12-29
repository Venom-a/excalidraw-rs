#!/bin/bash
# one-by-one.sh <part> <parts>: the interface tests with their pictures, each in a process of its own
t=$(grep "/ui-[0-9a-f]*$" files.txt); mkdir -p logs; bad=0
for n in $("$t" --list | sed -n 's/: test$//p' | awk -v p=$1 -v n=$2 'NR%n==p'); do
    s=$(date +%s); "$t" --exact "$n" > logs/one.txt 2>&1 & p=$!
    for i in $(seq 120); do kill -0 $p 2>/dev/null || break; sleep .5; done
    if kill -0 $p 2>/dev/null; then sudo kill -9 $p; echo "STUCK $n"; fi
    wait $p && r=ok || { r=FAILED; bad=1; cat logs/one.txt; }
    echo "$r $(($(date +%s) - s))s $n"
done | tee logs/one-by-one.log
exit $bad
