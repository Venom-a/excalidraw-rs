#!/bin/bash
# mac-tests.sh <seconds> <beginning of the file's name> [options]: runs tests, and stops them before they take the computer down
limit=$1; name=$2; shift 2
mkdir -p logs; bad=0
for t in $(grep "/$name-[0-9a-f]*$" files.txt); do
    n=$(basename "$t"); log="logs/$n.log"
    echo "== $n $*"
    "$t" "$@" > "$log" 2>&1 < /dev/null & p=$!
    s=0
    while kill -0 $p 2>/dev/null; do
        sleep 2; s=$((s + 2))
        rss=$(ps -o rss= -p $p | tr -d ' '); mb=$((${rss:-0} / 1024))
        [ $((s % 10)) = 0 ] && echo "${s}s ${mb} MB, load $(sysctl -n vm.loadavg), $(memory_pressure 2>/dev/null | tail -1), now: $(tail -1 "$log" | cut -c1-90)"
        if [ $s -ge "$limit" ] || [ $mb -ge 5000 ]; then
            echo "STOPPED after ${s}s with ${mb} MB"; bad=1
            sudo sample $p 2 -file "logs/$n.sample.txt" > /dev/null 2>&1 & w=$!
            sleep 12; sudo kill -9 $p $w 2>/dev/null
            break
        fi
    done
    wait $p || bad=1
    tail -40 "$log"
done
exit $bad
