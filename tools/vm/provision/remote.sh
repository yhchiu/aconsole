#!/bin/bash
set -eu
if [[ -z ${TMUX:-} ]]; then
    export TERM=xterm-256color
    exec tmux -f /dev/null new-session -s qa /usr/local/bin/lab
fi
tmux set -g status off
tmux set -g mouse on
tmux set -s set-clipboard off
export LC_ALL=C.UTF-8
row=$(printf '0123456789%.0s' {1..8})
first=$row$row'Z'
both=$first$'\n'$row'B'
printf '\033[2J\033[H%s\n%s\nREMOTE\n' "$first" "$row"B
read -rsn1 answer
[[ $answer == a ]]
tmux set -s set-clipboard external
tmux info | grep 'Ms:' | grep -qv missing
for text in "$first" "$both"; do
    tmux set-buffer -w -- "$text"
    [[ $(tmux save-buffer -) == "$text" ]]
    read -rsn1 answer
    [[ $answer == b ]]
done
tmp=$(mktemp -d)
cd "$tmp"
seq 200 | sed 's/^/ROW-/' >rows
vim -Nu NONE -i NONE -n rows
less -X rows
htop
git init -q
git config user.name QA
git config user.email qa@lab.example
for n in 1 2 3; do
    echo "$n" >>changes
    git add changes
    git commit -qm "change-$n"
done
head=$(git rev-parse HEAD)
if GIT_SEQUENCE_EDITOR='vim -Nu NONE -i NONE -n' git rebase -i HEAD~2; then exit 1; fi
[[ $(git rev-parse HEAD) == "$head" ]]
printf '\nREBASE-CANCELLED\n'
read -r answer
