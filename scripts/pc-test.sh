#!/usr/bin/env bash
# Checks how steadily FluxTuber runs on this computer and writes everything it saw into one text
# file, pc-test-result.txt, in the project folder. That file is meant to be sent to whoever helps
# with FluxTuber, so it keeps out user names, the computer's name, addresses and anything secret.
#
# It never touches your own FluxTuber: the server it starts keeps its data in a temporary folder
# and listens on another port, the window keeps its settings in that folder too, nothing is
# installed and nothing is left behind.
#
#   bash scripts/pc-test.sh               about 15 minutes, asks a few questions
#   bash scripts/pc-test.sh --minutes 60  a longer run under load
#   bash scripts/pc-test.sh --no-questions
#   bash scripts/pc-test.sh --no-window   without the FluxTuber window
set -u

VERSION=2
MINUTES=10
ASK=1
WINDOW=1
while [ $# -gt 0 ]; do
    case "$1" in
        --minutes) MINUTES="${2:-}"; shift 2 ;;
        --no-questions) ASK=0; shift ;;
        --no-window) WINDOW=0; shift ;;
        -h | --help) sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "Невідомий параметр: $1 (див. bash scripts/pc-test.sh --help)"; exit 2 ;;
    esac
done
case "$MINUTES" in '' | *[!0-9]*) echo "--minutes чекає ціле число хвилин"; exit 2 ;; esac
[ "$MINUTES" -lt 1 ] && MINUTES=1
[ -t 0 ] || ASK=0

cd "$(dirname "$0")/.." || exit 1
ROOT=$PWD
OUT="$ROOT/pc-test-result.txt"
WORK=$(mktemp -d -t fluxtuber-pc-test.XXXXXX) || exit 1
RAW="$WORK/raw.txt"
SERVER_PID=""
STUDIO_PID=""
WS_PIDS=""
PORT=""
: > "$RAW"

# ---------------------------------------------------------------------------------------------
# Writing

line() { printf '%s\n' "$*" | tee -a "$RAW"; }
note() { printf '%s\n' "$*" >> "$RAW"; }
title() { line ""; line "== $* =="; }
ok() { line "  так   $*"; }
bad() { line "  НІ    $*"; BAD=$((BAD + 1)); }
BAD=0

# Replaces what could tell who or where you are: the home folder, the user and computer names,
# addresses other than this computer's own, and long strings that look like keys or tokens.
clean() {
    local user host
    user=$(id -un 2>/dev/null || echo "")
    host=$(cat /proc/sys/kernel/hostname 2>/dev/null || hostname 2>/dev/null || echo "")
    # A name of one or two letters would hide too many ordinary words.
    [ ${#user} -lt 3 ] && user=""
    [ ${#host} -lt 3 ] && host=""
    # Package versions such as 1.2.15.3 look like addresses; those lines hold nothing private.
    sed -E \
        -e '/^  пакунок: /b' \
        -e "s#${WORK}#<тимчасова-тека>#g" \
        -e "s#${ROOT}#<тека-проєкту>#g" \
        -e "s#${HOME:-/nonexistent}#~#g" \
        ${user:+-e "s#\\b${user}\\b#<користувач>#g"} \
        ${host:+-e "s#\\b${host}\\b#<комп'ютер>#g"} \
        -e 's#\b127\.0\.0\.1\b#LOCALHOST-ADDR#g' \
        -e 's#\b([0-9]{1,3}\.){3}[0-9]{1,3}\b#<адреса>#g' \
        -e 's#LOCALHOST-ADDR#127.0.0.1#g' \
        -e 's#\b([0-9a-fA-F]{2}:){5}[0-9a-fA-F]{2}\b#<mac>#g' \
        -e 's#\b[A-Za-z0-9_+=-]{40,}\b#<довгий-рядок>#g' \
        -e 's#(token|secret|password|key)=[^ &"]+#\1=<приховано>#gi'
}

finish() {
    local code=$?
    trap - EXIT INT TERM
    stop_load
    [ -n "$STUDIO_PID" ] && kill "$STUDIO_PID" 2>/dev/null
    [ -n "$SERVER_PID" ] && kill "$SERVER_PID" 2>/dev/null
    sleep 1
    [ -n "$STUDIO_PID" ] && kill -9 "$STUDIO_PID" 2>/dev/null
    [ -n "$SERVER_PID" ] && kill -9 "$SERVER_PID" 2>/dev/null
    clean < "$RAW" > "$OUT"
    rm -rf "$WORK"
    echo
    if [ "$code" -ne 0 ] && [ "${DONE:-0}" != 1 ]; then
        echo "Перевірку перервано. Те, що встигло записатися, є у файлі:"
    else
        echo "Готово. Файл із результатом:"
    fi
    echo "  $OUT"
    echo "Надішли цей файл у чат. Git його не бачить і на GitHub він не потрапить."
}
trap finish EXIT
trap 'exit 130' INT TERM

ask() {
    # ask "question" -> answer in $ANSWER, written into the file too
    ANSWER="(не питали)"
    if [ "$ASK" = 1 ]; then
        printf '\n>>> %s ' "$1"
        read -r ANSWER || ANSWER=""
        [ -z "$ANSWER" ] && ANSWER="(без відповіді)"
    fi
    note "  питання: $1"
    note "  відповідь: $ANSWER"
}

# ---------------------------------------------------------------------------------------------
# Talking to the server

api() { # api METHOD PATH [JSON] -> body in $BODY, code in $CODE, seconds in $SECS
    local method=$1 path=$2 data=${3:-} out
    if [ -n "$data" ]; then
        out=$(curl -s --noproxy 127.0.0.1 -m 15 -X "$method" -H 'Content-Type: application/json' \
            --data-binary "$data" -w '\n%{http_code} %{time_total}' "http://127.0.0.1:$PORT$path")
    else
        out=$(curl -s --noproxy 127.0.0.1 -m 15 -X "$method" \
            -w '\n%{http_code} %{time_total}' "http://127.0.0.1:$PORT$path")
    fi
    BODY=$(printf '%s' "$out" | sed '$d')
    CODE=$(printf '%s' "$out" | tail -n1 | cut -d' ' -f1)
    SECS=$(printf '%s' "$out" | tail -n1 | cut -d' ' -f2)
    [ -z "$CODE" ] && CODE=000
    MS=$(awk -v s="${SECS:-0}" 'BEGIN{printf "%d", s*1000 + 0.5}')
}

field() { # field NAME < json -> the first value of "NAME": ...
    grep -o "\"$1\":\(\"[^\"]*\"\|[^,}]*\)" | head -n1 | cut -d: -f2- | tr -d '"'
}

free_port() {
    local p
    for p in $(seq 47810 47890); do
        if ! (exec 3<> "/dev/tcp/127.0.0.1/$p") 2> /dev/null; then
            echo "$p"
            return
        fi
    done
}

start_server() {
    "$ROOT/target/release/fluxtuber" --data-dir "$WORK/data" --listen "127.0.0.1:$PORT" \
        >> "$WORK/server.log" 2>&1 &
    SERVER_PID=$!
    local i
    for i in $(seq 1 300); do
        api GET /api/health
        [ "$CODE" = 200 ] && { STARTED_IN=$(awk "BEGIN{printf \"%.1f\", $i/10}"); return 0; }
        kill -0 "$SERVER_PID" 2> /dev/null || return 1
        sleep 0.1
    done
    return 1
}

# Memory in MiB and the CPU ticks a process has used so far.
rss_mib() { awk '/^VmRSS/ {printf "%.1f", $2/1024}' "/proc/$1/status" 2> /dev/null; }
ticks() { awk '{print $14 + $15}' "/proc/$1/stat" 2> /dev/null; }
fds() { ls "/proc/$1/fd" 2> /dev/null | wc -l; }
threads() { awk '/^Threads/ {print $2}' "/proc/$1/status" 2> /dev/null; }
HZ=$(getconf CLK_TCK 2> /dev/null || echo 100)

# An overlay the way OBS opens it: a WebSocket to /ws?overlay=true. Bash can speak it through
# /dev/tcp; the events are counted, not read.
overlay_client() {
    local n=$1
    local nonce
    # A WebSocket handshake asks for 16 random bytes in base64; they guard nothing.
    nonce=$(head -c 16 /dev/urandom | base64)
    exec 3<> "/dev/tcp/127.0.0.1/$PORT" || return
    printf 'GET /ws?overlay=true HTTP/1.1\r\nHost: 127.0.0.1:%s\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: %s\r\nSec-WebSocket-Version: 13\r\n\r\n' "$PORT" "$nonce" >&3
    cat <&3 > "$WORK/ws-$n.bin"
}

stop_load() {
    local p
    for p in $WS_PIDS; do
        pkill -P "$p" 2> /dev/null
        kill "$p" 2> /dev/null
    done
    WS_PIDS=""
}

# ---------------------------------------------------------------------------------------------

line "Перевірка FluxTuber на цьому комп'ютері (скрипт, версія $VERSION)"
line "Час початку (UTC): $(date -u '+%Y-%m-%d %H:%M')"
line "Коміт: $(git rev-parse --short HEAD 2> /dev/null || echo невідомо)$(git diff --quiet 2> /dev/null || echo ' (з місцевими змінами)')"
line "Тривалість навантаження: $MINUTES хв"
echo
echo "Твої власні налаштування й аватари FluxTuber ця перевірка не чіпає."
echo "Щоб перервати, натисни Ctrl+C: те, що встигло записатися, лишиться у файлі."

title "1. Комп'ютер"
line "  система: $(. /etc/os-release 2> /dev/null && echo "${PRETTY_NAME:-?}")"
line "  ядро: $(uname -r), $(uname -m)"
line "  процесорів: $(nproc 2> /dev/null || echo ?), пам'яті: $(awk '/^MemTotal/ {printf "%.1f ГіБ", $2/1048576}' /proc/meminfo)"
line "  перший процес (init): $(ps -p 1 -o comm= 2> /dev/null || echo ?)"
line "  сеанс: ${XDG_SESSION_TYPE:-не вказано}, стільниця: ${XDG_CURRENT_DESKTOP:-не вказано}"
line "  WAYLAND_DISPLAY: $([ -n "${WAYLAND_DISPLAY:-}" ] && echo є || echo немає), DISPLAY (X11): $([ -n "${DISPLAY:-}" ] && echo є || echo немає)"
for prog in pipewire wireplumber pipewire-pulse pulseaudio obs firefox; do
    if pgrep -x "$prog" > /dev/null 2>&1; then
        line "  запущено: $prog"
    fi
done
if command -v pacman > /dev/null 2>&1; then
    for pkg in pipewire pipewire-alsa pipewire-pulse wireplumber pulseaudio-alsa alsa-lib \
        xdg-desktop-portal obs-studio fluxtuber fluxtuber-studio; do
        v=$(pacman -Q "$pkg" 2> /dev/null) && line "  пакунок: $v"
    done
fi
line "  cargo: $(cargo --version 2> /dev/null || echo немає)"
if pgrep -x fluxtuber > /dev/null 2>&1; then
    line "  твій власний FluxTuber зараз працює (це не заважає перевірці)"
fi

title "2. Збирання програм"
echo "Збираю FluxTuber у теці проєкту (cargo build --release). Уперше це може тривати 10–20 хвилин,"
echo "далі лише кілька секунд. У систему нічого не встановлюється."
t0=$(date +%s)
cargo build --release --locked -p fluxtuber-server -p fluxtuber-studio 2>&1 | tee "$WORK/build.log"
built=${PIPESTATUS[0]}
if [ "$built" = 0 ] && [ -x target/release/fluxtuber ] && [ -x target/release/fluxtuber-studio ]; then
    ok "зібрано за $(( $(date +%s) - t0 )) с"
else
    bad "не зібралося; останні рядки:"
    tail -n 30 "$WORK/build.log" | sed 's/^/        /' | tee -a "$RAW"
    exit 1
fi

title "3. Запуск сервера"
PORT=$(free_port)
[ -z "$PORT" ] && { bad "не знайшлося вільного порту 47810–47890"; exit 1; }
if start_server; then
    ok "сервер відповів за $STARTED_IN с (порт $PORT, окрема тимчасова тека)"
else
    bad "сервер не запустився; його журнал:"
    tail -n 30 "$WORK/server.log" | sed 's/^/        /' | tee -a "$RAW"
    exit 1
fi

title "4. Сторінки й API"
for path in / /overlay /mic /editor /api/health /api/state /api/avatars /api/moods /api/local-mic; do
    api GET "$path"
    if [ "$CODE" = 200 ]; then ok "$path ($MS мс)"; else bad "$path відповів $CODE"; fi
done
api GET /api/avatars
AVATAR=$(printf '%s' "$BODY" | field id)
if [ -n "$AVATAR" ]; then
    ok "вбудований приклад-аватар є"
else
    bad "у списку аватарів немає жодного"
fi
api PUT /api/participants/1 "{\"display_name\":\"Перевірка\",\"avatar\":\"$AVATAR\",\"visible\":true}"
if [ "$CODE" = 204 ] || [ "$CODE" = 200 ]; then ok "«Додати себе» спрацювало"; else bad "«Додати себе» відповіло $CODE"; fi

title "5. Мікрофон у програмі"
api GET /api/local-mic
if printf '%s' "$BODY" | grep -q '"available":true'; then
    count=$(printf '%s' "$BODY" | grep -o '"id":"[^"]*"' | wc -l)
    line "  пристроїв звуку знайдено: $count"
    printf '%s' "$BODY" | grep -o '"name":"[^"]*"' | cut -d'"' -f4 | sed 's/^/    - /' | tee -a "$RAW"
    echo
    echo "Зараз FluxTuber послухає типовий мікрофон 8 секунд. Після Enter скажи щось уголос."
    ask "Натисни Enter і говори (або напиши «ні», щоб пропустити):"
    case "$ANSWER" in ні | н | no | n) line "  мікрофон пропущено" ;; *)
        api PUT /api/local-mic '{"enabled":true,"person":"1","device":null,"threshold":0.2,"hold_ms":300,"push_to_talk":false}'
        line "  увімкнення тривало $MS мс (відповідь $CODE)"
        err=$(printf '%s' "$BODY" | grep -o '"error":"[^"]*"' | cut -d'"' -f4)
        if printf '%s' "$BODY" | grep -q '"listening":true'; then
            ok "мікрофон відкрився: $(printf '%s' "$BODY" | grep -o '"device_name":"[^"]*"' | cut -d'"' -f4)"
            max=0
            spoke=0
            for _ in $(seq 1 32); do
                api GET /api/local-mic
                lv=$(printf '%s' "$BODY" | grep -o '"level":[0-9.]*' | cut -d: -f2)
                max=$(awk -v a="$max" -v b="${lv:-0}" 'BEGIN{print (b>a)?b:a}')
                api GET /api/state
                printf '%s' "$BODY" | grep -q '"speaking":\[[^]]*"1"' && spoke=1
                sleep 0.25
            done
            line "  найгучніше за 8 с: $(awk -v m="$max" 'BEGIN{printf "%.2f", m}') (0 = тиша, 1 = найгучніше)"
            if [ "$spoke" = 1 ]; then ok "аватар заговорив від голосу"; else bad "аватар так і не заговорив"; fi
        else
            bad "мікрофон не відкрився: ${err:-причина невідома}"
        fi
        api PUT /api/local-mic '{"enabled":false,"person":"1","device":null,"threshold":0.2,"hold_ms":300,"push_to_talk":false}'
        ;;
    esac
else
    bad "ця збірка без мікрофона"
fi

title "6. Вікно FluxTuber"
if [ "$WINDOW" = 1 ] && { [ -n "${WAYLAND_DISPLAY:-}" ] || [ -n "${DISPLAY:-}" ]; }; then
    mkdir -p "$WORK/config"
    XDG_CONFIG_HOME="$WORK/config" APP_LANG=uk "$ROOT/target/release/fluxtuber-studio" \
        --server "http://127.0.0.1:$PORT" > "$WORK/studio.log" 2>&1 &
    STUDIO_PID=$!
    sleep 5
    if kill -0 "$STUDIO_PID" 2> /dev/null; then
        ok "вікно запустилося (пам'ять $(rss_mib "$STUDIO_PID") МіБ)"
        ask "Чи відкрилося вікно FluxTuber і чи видно в ньому текст? (т/н)"
        echo "Вікно лишається відкритим на час навантаження, його можна не чіпати."
    else
        bad "вікно закрилося саме; його журнал:"
        tail -n 20 "$WORK/studio.log" | sed 's/^/        /' | tee -a "$RAW"
        STUDIO_PID=""
    fi
else
    line "  пропущено (без вікна або немає графічного сеансу)"
fi

title "7. OBS і браузер"
if [ "$ASK" = 1 ]; then
    ask "Перевірити оверлей в OBS або в Firefox своїми очима? Це 1–2 хвилини (т/н)"
    case "$ANSWER" in т | так | y | yes | Т | Так)
        echo
        echo "Додай в OBS джерело «Браузер» (Browser Source) з адресою нижче, або відкрий її у Firefox:"
        echo
        echo "    http://127.0.0.1:$PORT/overlay"
        echo
        echo "Півхвилини аватар «говоритиме» сам: раз на секунду рот відкривається й закривається."
        ask "Натисни Enter, коли адреса відкрита:"
        for i in $(seq 1 30); do
            api POST /api/speaking "{\"fluxer_user_id\":\"1\",\"speaking\":$([ $((i % 2)) = 1 ] && echo true || echo false)}"
            sleep 1
        done
        api POST /api/speaking '{"fluxer_user_id":"1","speaking":false}'
        ask "Де ти дивився (OBS чи Firefox, яка версія, якщо знаєш)?"
        ask "Чи був аватар видно, а фон прозорим, без зеленого чи чорного? (т/н)"
        ask "Чи відкривався й закривався рот раз на секунду, без затримок і смикань? (т/н)"
        echo "Джерело в OBS можна видалити: ця адреса зникне, щойно скінчиться перевірка."
        ;;
    *) line "  пропущено" ;;
    esac
else
    line "  пропущено (без питань)"
fi

title "8. Навантаження: $MINUTES хв"
echo "Тепер FluxTuber $MINUTES хв працює так, ніби до нього під'єднано 5 оверлеїв OBS, а аватар"
echo "говорить і міняє вирази. Кожні 30 с з'являється рядок; комп'ютером можна користуватися далі."
for n in 1 2 3 4 5; do
    overlay_client "$n" &
    WS_PIDS="$WS_PIDS $!"
done
line "  час | сервер: пам'ять МіБ, процесор %, потоки, файли | відповідь мс | вікно: пам'ять МіБ, процесор %"
end=$(( $(date +%s) + MINUTES * 60 ))
s_t0=$(ticks "$SERVER_PID"); w_t0=$(ticks "${STUDIO_PID:-0}"); t_prev=$(date +%s)
s_first=$(rss_mib "$SERVER_PID"); s_max=$s_first; fd_first=$(fds "$SERVER_PID")
slow=0; fails=0; step=0; talk=false
while [ "$(date +%s)" -lt "$end" ]; do
    step=$((step + 1))
    talk=$([ "$talk" = true ] && echo false || echo true)
    api POST /api/speaking "{\"fluxer_user_id\":\"1\",\"speaking\":$talk}"
    [ "$CODE" = 204 ] || fails=$((fails + 1))
    if [ $((step % 10)) = 0 ]; then
        api POST /api/people/1/expression/next
    fi
    if [ $((step % 60)) = 0 ]; then
        if ! kill -0 "$SERVER_PID" 2> /dev/null; then bad "сервер упав під час навантаження"; break; fi
        api GET /api/health
        ms=$MS
        [ "$CODE" = 200 ] || fails=$((fails + 1))
        [ "$ms" -gt 500 ] && slow=$((slow + 1))
        now=$(date +%s); dt=$((now - t_prev)); [ "$dt" -lt 1 ] && dt=1
        s_t=$(ticks "$SERVER_PID"); s_cpu=$(awk -v a="$s_t0" -v b="$s_t" -v d="$dt" -v h="$HZ" 'BEGIN{printf "%.1f", (b-a)*100/h/d}')
        s_rss=$(rss_mib "$SERVER_PID")
        s_max=$(awk -v a="$s_max" -v b="$s_rss" 'BEGIN{print (b>a)?b:a}')
        w_txt="-"
        if [ -n "$STUDIO_PID" ]; then
            if kill -0 "$STUDIO_PID" 2> /dev/null; then
                w_t=$(ticks "$STUDIO_PID")
                w_txt="$(rss_mib "$STUDIO_PID"), $(awk -v a="$w_t0" -v b="$w_t" -v d="$dt" -v h="$HZ" 'BEGIN{printf "%.1f", (b-a)*100/h/d}')"
                w_t0=$w_t
            else
                bad "вікно закрилося під час навантаження"
                STUDIO_PID=""
            fi
        fi
        line "  $(date -u +%H:%M:%S) | $s_rss, $s_cpu, $(threads "$SERVER_PID"), $(fds "$SERVER_PID") | $ms | $w_txt"
        s_t0=$s_t; t_prev=$now
    fi
    sleep 0.5
done
stop_load
sleep 1
got=0
for n in 1 2 3 4 5; do
    b=$(stat -c %s "$WORK/ws-$n.bin" 2> /dev/null || echo 0)
    [ "${b:-0}" -gt 1000 ] && got=$((got + 1))
done
line "  пам'ять сервера: на початку $s_first МіБ, найбільше $s_max МіБ, наприкінці $(rss_mib "$SERVER_PID") МіБ"
line "  відкритих файлів сервера: на початку $fd_first, наприкінці $(fds "$SERVER_PID")"
if [ "$fails" = 0 ]; then ok "усі запити під час навантаження вдалися"; else bad "$fails запитів не вдалися"; fi
if [ "$slow" = 0 ]; then ok "сервер щоразу відповідав швидше ніж за пів секунди"; else bad "$slow разів сервер відповідав довше за пів секунди"; fi
if [ "$got" = 5 ]; then ok "усі 5 оверлеїв отримували події"; else bad "події отримували лише $got оверлеїв із 5"; fi
sleep 2
api GET /api/health
if [ "$CODE" = 200 ]; then ok "після того, як оверлеї раптово відпали, сервер працює далі"; else bad "після того, як оверлеї відпали, сервер не відповідає"; fi

title "9. Перезапуск і аварійна зупинка"
t0=$(date +%s%N)
kill "$SERVER_PID"
for _ in $(seq 1 100); do kill -0 "$SERVER_PID" 2> /dev/null || break; sleep 0.1; done
if kill -0 "$SERVER_PID" 2> /dev/null; then
    bad "сервер не зупинився за 10 с після звичайної зупинки"
    kill -9 "$SERVER_PID"
else
    ok "сервер зупинився за $(( ($(date +%s%N) - t0) / 1000000 )) мс"
fi
sleep 1
if start_server; then ok "знову запустився за $STARTED_IN с"; else bad "знову не запустився"; exit 1; fi
api GET /api/state
if printf '%s' "$BODY" | grep -q '"fluxer_user_id":"1"'; then ok "після перезапуску людина в списку лишилася"; else bad "після перезапуску список людей порожній"; fi
kill -9 "$SERVER_PID"
sleep 1
if start_server; then ok "після аварійної зупинки (kill -9) запустився за $STARTED_IN с"; else bad "після аварійної зупинки не запустився"; exit 1; fi
api GET /api/state
if printf '%s' "$BODY" | grep -q '"fluxer_user_id":"1"'; then ok "після аварійної зупинки дані цілі"; else bad "після аварійної зупинки список людей порожній"; fi
if [ -n "$STUDIO_PID" ]; then
    sleep 5
    if kill -0 "$STUDIO_PID" 2> /dev/null; then
        ok "вікно пережило обидва перезапуски сервера"
        ask "Чи вікно саме знову під'єдналося до сервера (немає червоного повідомлення про з'єднання)? (т/н)"
    else
        bad "вікно закрилося, коли сервер перезапускався"
        STUDIO_PID=""
    fi
fi

title "10. Помилки в журналах"
for log in server studio; do
    f="$WORK/$log.log"
    [ -f "$f" ] || continue
    sed -E 's/\x1b\[[0-9;]*m//g' "$f" > "$f.plain"
    f="$f.plain"
    warn=$(grep -c ' WARN ' "$f"); error=$(grep -cE ' ERROR |panicked' "$f")
    line "  $log: попереджень $warn, помилок $error"
    grep -E ' WARN | ERROR |panicked' "$f" | sed -E 's/^[^ ]+ +//' |
        sort | uniq -c | sort -rn | head -n 15 | sed 's/^/      /' | tee -a "$RAW"
done

title "Підсумок"
if [ "$BAD" = 0 ]; then line "  Усе пройшло без помилок."; else line "  Не так пішло: $BAD (рядки з «НІ» вище)."; fi
ask "Хочеш щось додати своїми словами? (Enter, щоб пропустити)"
line "Кінець (UTC): $(date -u '+%Y-%m-%d %H:%M')"
DONE=1
