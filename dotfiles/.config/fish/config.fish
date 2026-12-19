source /usr/share/cachyos-fish-config/cachyos-config.fish

# overwrite greeting
# potentially disabling fastfetch
#function fish_greeting
#    # smth smth
#end

# Starship prompt (colors from Noctalia)
if status is-interactive
    starship init fish | source
end
