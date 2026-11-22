#!/usr/bin/env bash
# Claude Code status line — robbyrussell base + visual context bar, threshold colors, icons

input=$(cat)

# One jq call reads every field, because the status line redraws often.
# The fields are joined with the unit separator: a tab would let read merge empty fields.
IFS=$'\x1f' read -r cwd model output_style remaining used_tokens window_size rate_5h rate_7d cost < <(
  printf '%s' "$input" | jq -r '[
    (.workspace.current_dir // .cwd // ""),
    (.model.display_name // ""),
    (.output_style.name // ""),
    (.context_window.remaining_percentage // ""),
    (.context_window.total_input_tokens // ""),
    (.context_window.context_window_size // ""),
    (.rate_limits.five_hour.used_percentage // ""),
    (.rate_limits.seven_day.used_percentage // ""),
    (.cost.total_cost_usd // 0)
  ] | map(tostring) | join("\u001f")'
)
dir=$(basename "$cwd")

# Git branch (skip optional locks)
git_branch=""
if git -C "$cwd" rev-parse --git-dir > /dev/null 2>&1; then
  git_branch=$(git -C "$cwd" -c core.hooksPath=/dev/null symbolic-ref --short HEAD 2>/dev/null \
    || git -C "$cwd" rev-parse --short HEAD 2>/dev/null)
fi

# The whystack mode of this repo: the mode that whystack applied, from the whystack home.
# When the top-level mode key of .whystack/config.toml picks another mode, the status line shows that pick after an arrow.
mode="" mode_pick=""
if [ -n "$git_branch" ]; then
  top=$(git -C "$cwd" rev-parse --show-toplevel 2>/dev/null)
  if [ -n "$top" ]; then
    top=$(cd "$top" && pwd -P)
    # With a home, whystack keeps the state in its projects/ folder. Without one, in the older use/ folder.
    home="${WHYSTACK_HOME:-$HOME/.whystack}"
    if [ -d "$home/roles" ]; then
      applied="$home/projects/$(printf '%s' "$top" | tr '/' '-')-$(printf '%s' "$top" | cksum | cut -d ' ' -f 1)/name"
    else
      applied="${XDG_STATE_HOME:-$HOME/.local/state}/whystack/use/$(printf '%s' "$top" | tr '/' '_')/name"
    fi
    [ -f "$applied" ] && mode=$(cat "$applied")
    [ -f "$top/.whystack/config.toml" ] &&
      mode_pick=$(sed -n -e '/^[[:space:]]*\[/q' -e 's/^[[:space:]]*["'\'']\{0,1\}mode["'\'']\{0,1\}[[:space:]]*=[[:space:]]*["'\'']\([^"'\'']*\)["'\''].*/\1/p' "$top/.whystack/config.toml" | head -n 1)
    [ "$mode_pick" = "$mode" ] && mode_pick=""
    [ "$mode_pick" = none ] && [ -z "$mode" ] && mode_pick=""
  fi
fi

git_dirty=""
if [ -n "$git_branch" ]; then
  if ! git -C "$cwd" diff --quiet 2>/dev/null || ! git -C "$cwd" diff --cached --quiet 2>/dev/null; then
    git_dirty=1
  fi
fi

GREEN='\033[1;32m'
CYAN='\033[0;36m'
BLUE='\033[1;34m'
RED='\033[0;31m'
YELLOW='\033[0;33m'
MAGENTA='\033[0;35m'
DIM='\033[2;37m'
RESET='\033[0m'

# Pick a color by percentage with custom thresholds.
# args: value good_max ok_max  (value <= good_max => green, <= ok_max => yellow, else red)
color_for() {
  local v=$1 good=$2 ok=$3
  if [ "$(printf '%.0f' "$v")" -le "$good" ]; then
    printf '%b' "$GREEN"
  elif [ "$(printf '%.0f' "$v")" -le "$ok" ]; then
    printf '%b' "$YELLOW"
  else
    printf '%b' "$RED"
  fi
}

# Render a 10-segment bar for a 0-100 value, colored by remaining (more = greener)
bar_for() {
  local pct=$1
  local filled=$(( ($(printf '%.0f' "$pct") + 5) / 10 ))
  [ "$filled" -lt 0 ] && filled=0
  [ "$filled" -gt 10 ] && filled=10
  local empty=$(( 10 - filled ))
  local col
  if [ "$filled" -ge 5 ]; then
    col=$GREEN
  elif [ "$filled" -ge 3 ]; then
    col=$YELLOW
  else
    col=$RED
  fi
  local b="" i=0
  while [ "$i" -lt "$filled" ]; do b="${b}▰"; i=$((i+1)); done
  local bar_filled="${col}${b}${RESET}"
  b=""; i=0
  while [ "$i" -lt "$empty" ]; do b="${b}▱"; i=$((i+1)); done
  printf '%b%b%b' "$bar_filled" "$DIM" "$b"
}

# Humanize a token count: 15500 -> 16k, 1500000 -> 1.5M
humanize() {
  local n=$1
  if [ "$n" -ge 1000000 ]; then
    printf '%s.%sM' "$((n / 1000000))" "$(( (n % 1000000) / 100000 ))"
  elif [ "$n" -ge 1000 ]; then
    printf '%sk' "$(( (n + 500) / 1000 ))"
  else
    printf '%s' "$n"
  fi
}

SEP="${DIM}│${RESET}"

arrow="${GREEN}➜${RESET}"
dir_part="${CYAN}${dir}${RESET}"

git_part=""
if [ -n "$git_branch" ]; then
  if [ -n "$git_dirty" ]; then
    git_part=" ${BLUE}git:(${RED}${git_branch}${BLUE})${RESET} ${YELLOW}✗${RESET}"
  else
    git_part=" ${BLUE}git:(${RED}${git_branch}${BLUE})${RESET}"
  fi
fi

segments=()
if [ -n "$mode" ] || [ -n "$mode_pick" ]; then
  mode_seg="${CYAN}◆ ${mode:-no mode}"
  [ -n "$mode_pick" ] && mode_seg="${mode_seg} ${YELLOW}→ ${mode_pick}"
  segments+=("${mode_seg}${RESET}")
fi
[ -n "$model" ] && segments+=("${MAGENTA}✦ ${model}${RESET}")
[ -n "$output_style" ] && segments+=("${DIM}❖ ${output_style}${RESET}")
if [ -n "$remaining" ]; then
  rem_int=$(printf '%.0f' "$remaining")
  if [ "$rem_int" -ge 50 ]; then ctx_col=$GREEN
  elif [ "$rem_int" -ge 25 ]; then ctx_col=$YELLOW
  else ctx_col=$RED; fi
  if [ -n "$used_tokens" ] && [ -n "$window_size" ] && [ "$window_size" -gt 0 ]; then
    ctx_label="$(humanize "$used_tokens")/$(humanize "$window_size")"
  else
    ctx_label="${rem_int}%"
  fi
  segments+=("$(bar_for "$remaining")${RESET} ${ctx_col}${ctx_label}${RESET}")
fi
[ -n "$rate_5h" ] && segments+=("$(color_for "$rate_5h" 60 85)◷ 5h $(printf '%.0f' "$rate_5h")%${RESET}")
[ -n "$rate_7d" ] && segments+=("$(color_for "$rate_7d" 60 85)◷ 7d $(printf '%.0f' "$rate_7d")%${RESET}")
segments+=("${GREEN}\$$(printf '%.2f' "$cost")${RESET}")

meta_part=""
for seg in "${segments[@]}"; do
  if [ -z "$meta_part" ]; then
    meta_part=" ${seg}"
  else
    meta_part="${meta_part} ${SEP} ${seg}"
  fi
done

printf "%b %b%b%b" "$arrow" "$dir_part" "$git_part" "$meta_part"
