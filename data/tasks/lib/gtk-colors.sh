# Stand-ins for the colour files gtk.css imports (sourced by gtk-theme.sh; not a task).
# GTK resolves colour names when it draws, so noctalia.css may name colours that colors.css defines
# and that KDE rewrites with every colour scheme: the apps follow without this running again.
GC_MARK='/* Andalus: '

gc_kde() { case ":${XDG_CURRENT_DESKTOP:-}:" in *:KDE:*) have kreadconfig6 ;; *) false ;; esac; }

# gc_color <group> <key> <fallback>: a colour of the KDE scheme in use, #rrggbb
gc_color() {
  local v; v="$(kreadconfig6 --file kdeglobals --group "$1" --key "$2" 2>/dev/null || true)"
  case "$v" in
    '#'??????) echo "$v" ;;
    [0-9]*,[0-9]*,[0-9]*) local r g b; IFS=, read -r r g b _ <<< "$v"; printf '#%02x%02x%02x\n' "$r" "$g" "$b" ;;
    *) echo "$3" ;;
  esac
}

# gc_standin <file>: the stand-in for colors.css, noctalia.css or another imported file
gc_standin() {
  if ! gc_kde; then echo "${GC_MARK}empty until the program that themes GTK writes this file */"; return; fi
  case "$1" in
    colors.css)
      echo "${GC_MARK}the KDE colours, until KDE writes this file itself */"
      local n g k d
      while read -r n g k d; do echo "@define-color ${n}_breeze $(gc_color "$g" "$k" "$d");"; done <<'LIST'
theme_bg_color Colors:Window BackgroundNormal #eff0f1
theme_fg_color Colors:Window ForegroundNormal #232629
theme_base_color Colors:View BackgroundNormal #ffffff
theme_text_color Colors:View ForegroundNormal #232629
theme_header_background Colors:Header BackgroundNormal #dee0e2
theme_header_foreground Colors:Header ForegroundNormal #232629
theme_selected_bg_color Colors:Selection BackgroundNormal #3daee9
theme_selected_fg_color Colors:Selection ForegroundNormal #ffffff
link_color Colors:View ForegroundLink #2980b9
LIST
      ;;
    noctalia.css)
      echo "${GC_MARK}the KDE colours (colors.css) under the names adw-gtk3 and libadwaita use; Noctalia replaces this file */"
      local n c
      while read -r n c; do echo "@define-color $n @${c};"; done <<'LIST'
accent_color link_color_breeze
accent_bg_color theme_selected_bg_color_breeze
accent_fg_color theme_selected_fg_color_breeze
window_bg_color theme_bg_color_breeze
window_fg_color theme_fg_color_breeze
view_bg_color theme_base_color_breeze
view_fg_color theme_text_color_breeze
headerbar_bg_color theme_header_background_breeze
headerbar_fg_color theme_header_foreground_breeze
headerbar_backdrop_color window_bg_color
popover_bg_color theme_base_color_breeze
popover_fg_color theme_text_color_breeze
card_bg_color theme_base_color_breeze
card_fg_color theme_text_color_breeze
dialog_bg_color theme_bg_color_breeze
dialog_fg_color theme_fg_color_breeze
overview_bg_color theme_bg_color_breeze
overview_fg_color theme_fg_color_breeze
sidebar_bg_color theme_header_background_breeze
sidebar_fg_color theme_header_foreground_breeze
sidebar_backdrop_color window_bg_color
secondary_sidebar_bg_color theme_bg_color_breeze
secondary_sidebar_fg_color theme_fg_color_breeze
theme_selected_bg_color accent_bg_color
theme_selected_fg_color accent_fg_color
theme_unfocused_fg_color window_fg_color
theme_unfocused_text_color view_fg_color
theme_unfocused_bg_color window_bg_color
theme_unfocused_base_color view_bg_color
theme_unfocused_selected_bg_color accent_bg_color
theme_unfocused_selected_fg_color accent_fg_color
LIST
      ;;
    *) echo "${GC_MARK}empty until the program that themes GTK writes this file */" ;;
  esac
}
