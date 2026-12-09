#!/bin/bash
# Starvation test: two windows play the same plan at once, alone on their cores or forced to share
# one core (affinity re-set every 0.5 s, the manager re-pins within ~3 s), with steady on or off.
#   mech/det_starve.sh PID_A PID_B PLAN REPEATS OUTDIR
A=$1; B=$2; PLAN=$3; N=$4; OUT=$5
cd /home/inf1nite-lo0p/inf1nite-lo0p/shc
run() { # tag steady starve
  local hog=""
  if [ "$3" = 1 ]; then
    powershell.exe -NoProfile -Command "while(\$true){ try{(Get-Process -Id $A).ProcessorAffinity=8192; (Get-Process -Id $B).ProcessorAffinity=8192}catch{}; Start-Sleep -Milliseconds 500 }" >/dev/null 2>&1 &
    hog=$!
  fi
  for p in $A $B; do STEADY=$2 python3 mech/det_play.py $p - $N $OUT/st_$1_$p.jsonl $PLAN > $OUT/st_$1_$p.log 2>&1 & done
  wait $(jobs -p | grep -v "^$hog$")
  [ -n "$hog" ] && kill $hog
}
run on_free on 0
run on_starved on 1
run off_starved off 1
run off_free off 0
