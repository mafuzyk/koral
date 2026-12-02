# Koral zsh integration (loaded via temporary ZDOTDIR without modifying user dotfiles).

if [[ -n "${KORAL_ZSH_ZDOTDIR+x}" ]]; then
    ZDOTDIR="$KORAL_ZSH_ZDOTDIR"
    unset KORAL_ZSH_ZDOTDIR
else
    unset ZDOTDIR
fi

if [[ -r "${ZDOTDIR:-$HOME}/.zshenv" ]]; then
    source "${ZDOTDIR:-$HOME}/.zshenv"
fi

if [[ -o interactive && -z "${KORAL_SHELL_INTEGRATION:-}" ]]; then
    export KORAL_SHELL_INTEGRATION=1

    __koral_urlencode() {
        emulate -L zsh
        local LC_ALL=C p="$1" out="" i ch hex
        for ((i = 1; i <= ${#p}; i++)); do
            ch="${p[i]}"
            case "$ch" in
                [a-zA-Z0-9._~/-]) out+="$ch" ;;
                *) printf -v hex '%%%02X' "'$ch"; out+="$hex" ;;
            esac
        done
        print -rn -- "$out"
    }

    __koral_precmd() {
        local last_status=$?
        if [[ -n "${__koral_ran:-}" ]]; then
            unset __koral_ran
            printf '\e]133;D;%d\a' "$last_status"
        fi
        printf '\e]7;file://%s%s\a' "${HOST:-localhost}" "$(__koral_urlencode "$PWD")"
        printf '\e]133;A\a'
        if [[ "${PS1:-}" != *$'\e]133;B\a'* ]]; then
            PS1="${PS1:-}"$'%{\e]133;B\a%}'
        fi
    }

    __koral_preexec() {
        __koral_ran=1
        local encoded
        if (( ${#1} <= 16000 )); then
            encoded=$(__koral_urlencode "$1")
            if (( ${#encoded} <= 60000 )); then
                printf '\e]133;C;cmdline_url=%s\a' "$encoded"
                return
            fi
        fi
        printf '\e]133;C\a'
    }

    autoload -Uz add-zsh-hook
    add-zsh-hook precmd __koral_precmd
    add-zsh-hook preexec __koral_preexec
fi
