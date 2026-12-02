# Koral bash integration (sourced via --rcfile without modifying user rc files).

if [[ -r /etc/bash.bashrc ]]; then
    source /etc/bash.bashrc
fi
if [[ -r "${HOME}/.bashrc" ]]; then
    source "${HOME}/.bashrc"
fi

[[ $- == *i* ]] || return 0
if [[ "${__koral_integrated:-}" == 1 ]]; then
    return 0
fi
__koral_integrated=1
export KORAL_SHELL_INTEGRATION=1

__koral_nil=""

__koral_urlencode() {
    local LC_ALL=C path="$1" out="" i ch hex
    for ((i = 0; i < ${#path}; i++)); do
        ch="${path:i:1}"
        case "$ch" in
            [a-zA-Z0-9._~/-]) out+="$ch" ;;
            *) printf -v hex '%%%02X' "'$ch"; out+="$hex" ;;
        esac
    done
    printf '%s' "$out"
}

__koral_history_record() {
    local HISTTIMEFORMAT=''
    builtin history 1
}

__koral_preexec() {
    # PS0 runs after Bash has parsed the entire command. History may omit
    # entries by user policy; never substitute an old entry for this command.
    local record command encoded
    record=$(__koral_history_record)
    if [[ -o history && -n "$record" && "$record" != "$__koral_previous_history" ]]; then
        # Use the exact record just compared. `fc -ln -1` can refer to
        # a different entry after multiline Readline history handling.
        if [[ "$record" =~ ^[[:blank:]]*[0-9]+[\ *][[:blank:]](.*)$ ]]; then
            command="${BASH_REMATCH[1]}"
        fi
        if [[ -n "$command" && ${#command} -le 16000 ]]; then
            encoded=$(__koral_urlencode "$command")
            if [[ ${#encoded} -le 60000 ]]; then
                printf '\e]133;C;cmdline_url=%s\a' "$encoded"
                return
            fi
        fi
    fi
    printf '\e]133;C\a'
}

__koral_precmd() {
    local status=$?
    if [[ -n "${__koral_ran:-}" ]]; then
        unset __koral_ran
        printf '\e]133;D;%d\a' "$status"
    fi
    __koral_previous_history=$(__koral_history_record)
    printf '\e]7;file://%s%s\a' "${HOSTNAME:-localhost}" "$(__koral_urlencode "$PWD")"
    printf '\e]133;A\a'
    return "$status"
}

if [[ "$(declare -p PROMPT_COMMAND 2>/dev/null)" == "declare -a "* ]]; then
    PROMPT_COMMAND=(__koral_precmd "${PROMPT_COMMAND[@]}")
elif [[ -n "${PROMPT_COMMAND:-}" ]]; then
    PROMPT_COMMAND="__koral_precmd;${PROMPT_COMMAND}"
else
    PROMPT_COMMAND=__koral_precmd
fi

if [[ "${PS1:-}" != *"133;B"* ]]; then
    PS1="${PS1:-}\[\e]133;B\a\]"
fi

PS0="${PS0:-}\${__koral_nil:\${__koral_ran:=1}:0}\$(__koral_preexec)"
