#!/usr/bin/env bash
# Claude Code status line — robbyrussell base + visual context bar, threshold colors, icons

input=$(cat)

# One jq call reads every field, because the status line redraws often.
# The fields are joined with the unit separator: a tab would let read merge empty fields.
IFS=$'\x1f' read -r cwd project_dir model output_style remaining used_tokens window_size rate_5h rate_7d cost < <(
  # Claude Code can send a display name with no version, such as "Opus". Then the model id gives the name and the version:
  # claude-opus-5-5 becomes "Opus 5.5". The id can have a date, a [1m] tag, a cloud prefix, or a -v1:0 suffix.
  printf '%s' "$input" | jq -r '
  def model_name:
    (.model.display_name // "") as $shown
    | if ($shown | test("[0-9]")) then $shown
      else ((.model.id // "") | sub("^.*claude-"; "") | sub("\\[.*$"; "") | sub("-v[0-9]+(:[0-9]+)?$"; "")
        | sub("-[0-9]{8}$"; "") | split("-")) as $parts
      | ([$parts[] | select(test("^[a-z]+$")) | (.[:1] | ascii_upcase) + .[1:]] | join(" ")) as $name
      | ([$parts[] | select(test("^[0-9]+$"))] | join(".")) as $version
      | if $name == "" or $version == "" then $shown else "\($name) \($version)" end
      end;
  [
    (.workspace.current_dir // .cwd // ""),
    (.workspace.project_dir // ""),
    model_name,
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

# The whystack mode of this project: the mode that whystack applied, from the whystack home.
# When the top-level mode key of .whystack/config.toml picks another mode, the status line shows that pick after an arrow.
# A project can have no git, so the walk goes up from the folder where the session started to the project top.
# whystack applies a mode only at a project top, so the nearest folder with an applied mode or a .whystack/config.toml is the top.
# A folder with .git is a project of its own, so the walk stops there. It also stops below the home folder, which gets no mode.
# Claude Code reads .claude/ at the top of a git repo, but with no git only in the folder where the session started.
# So a session that started below the top of a project with no git has no mode, and the status line says so.
mode="" mode_pick="" mode_off=""
whystack_home="${WHYSTACK_HOME:-$HOME/.whystack}"
user_home=$(cd "$HOME" 2>/dev/null && pwd -P)
start=$(cd "${project_dir:-$cwd}" 2>/dev/null && pwd -P)
d="$start"
while [ -n "$d" ] && [ "$d" != / ] && [ "$d" != "$user_home" ]; do
  # With a home, whystack keeps the state in its projects/ folder. Without one, in the older use/ folder.
  if [ -d "$whystack_home/roles" ]; then
    applied="$whystack_home/projects/$(printf '%s' "$d" | tr '/' '-')-$(printf '%s' "$d" | cksum | cut -d ' ' -f 1)/name"
  else
    applied="${XDG_STATE_HOME:-$HOME/.local/state}/whystack/use/$(printf '%s' "$d" | tr '/' '_')/name"
  fi
  if [ -f "$applied" ] || [ -f "$d/.whystack/config.toml" ] || [ -e "$d/.git" ]; then
    [ -f "$applied" ] && mode=$(cat "$applied")
    [ -f "$d/.whystack/config.toml" ] &&
      mode_pick=$(sed -n -e '/^[[:space:]]*\[/q' -e 's/^[[:space:]]*["'\'']\{0,1\}mode["'\'']\{0,1\}[[:space:]]*=[[:space:]]*["'\'']\([^"'\'']*\)["'\''].*/\1/p' "$d/.whystack/config.toml" | head -n 1)
    [ "$d" = "$start" ] || [ -e "$d/.git" ] || mode_off=1
    break
  fi
  d=$(dirname "$d")
done
[ "$mode_pick" = "$mode" ] && mode_pick=""
[ "$mode_pick" = none ] && [ -z "$mode" ] && mode_pick=""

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
  [ -n "$mode_off" ] && mode_seg="${mode_seg} ${RED}✗ not loaded"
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
