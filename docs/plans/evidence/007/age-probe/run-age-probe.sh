#!/usr/bin/env bash
# PLAN-007 T-01：宿主与客户端两个进程走 RenderQueue 管道。
# 用法：run-age-probe.sh <out-dir> [host extra args]
# 环境：AUTOPUB_AGE_WHEEL="次数,每次格数"（负值向下），默认 "3,3"。
O=$1; shift; rm -rf "$O"; mkdir -p "$O"
B=D:/autostack/.wt/pub-006/auto-pub/target/debug/auto-pub-age-probe.exe
PIPE="autopub-age-probe-$$-$RANDOM"
export AUTOPUB_AUTODOWN=D:/autostack/auto-down/autodown/prototypes/publishing
export AUTOPUB_PYTHON=D:/autostack/auto-pub/.tools/venv/Scripts/python.exe
export PLAN082_AUTO=D:/autostack/.wt/pub-005-legacy/auto-man/target/debug/auto.exe
export AUTOPUB_AGE_WHEEL="${AUTOPUB_AGE_WHEEL:-3,3}"
T0=$(date +%s%N)
"$B" host "$PIPE" "$O/host" "$@" > "$O/host.log" 2>&1 &
HOST=$!
sleep 1.5
rm -f "$O/client-diag.log"; AUTOPUB_AGE_WHEEL="${AUTOPUB_AGE_WHEEL:-3,3}" AUTO_PLAN060_DIAG="$O/client-diag.log" "$B" client "$PIPE" "$O/client" > "$O/client.log" 2>&1 &
CLIENT=$!
wait $CLIENT; CE=$?
wait $HOST; HE=$?
T1=$(date +%s%N)
echo "host exit=$HE client exit=$CE wall=$(( (T1 - T0) / 1000000 ))ms"
