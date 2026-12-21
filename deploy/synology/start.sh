#!/bin/bash
set -euo pipefail
cidr=${XANODE_CLIENT_CIDR:?Set client CIDR}
bind=${XANODE_DB_BIND:?Set private bind address}
private_ipv4() {
    local address=$1 prefix=$2 a b c d octet
    [[ "$address" =~ ^[0-9]{1,3}(\.[0-9]{1,3}){3}$ && "$prefix" =~ ^[0-9]{1,2}$ ]] || return 1
    IFS=. read -r a b c d <<< "$address"
    for octet in "$a" "$b" "$c" "$d"; do [[ "$octet" == 0 || "$octet" != 0* ]] && ((octet<=255)) || return 1; done
    ((prefix<=32)) || return 1
    (( (a==10 && prefix>=8) || (a==127 && prefix>=8) || (a==172 && b>=16 && b<=31 && prefix>=12) || (a==192 && b==168 && prefix>=16) || (a==100 && b>=64 && b<=127 && prefix>=10) ))
}
private_ipv4 "$bind" 32 || { echo 'Use a private IPv4 bind address' >&2; exit 1; }
IFS=, read -ra clients <<< "$cidr"
for client in "${clients[@]}"; do
    [[ "$client" == */* ]] && private_ipv4 "${client%/*}" "${client#*/}" || { echo 'Use private client CIDRs' >&2; exit 1; }
done
install -d -m 0750 -o postgres -g postgres /run/xanode-tls
install -m 0644 -o postgres -g postgres /input/tls/server.crt /run/xanode-tls/server.crt
install -m 0600 -o postgres -g postgres /input/tls/server.key /run/xanode-tls/server.key
{
    printf 'local all postgres peer\nlocal all all reject\n'
    for client in "${clients[@]}"; do printf 'hostssl xanode xanode_app %s scram-sha-256\n' "$client"; done
    printf 'host all all 0.0.0.0/0 reject\nhost all all ::/0 reject\n'
} > /run/xanode-tls/pg_hba.conf
chmod 0644 /run/xanode-tls/pg_hba.conf
exec docker-entrypoint.sh postgres -c ssl=on -c ssl_min_protocol_version=TLSv1.2 -c ssl_cert_file=/run/xanode-tls/server.crt -c ssl_key_file=/run/xanode-tls/server.key -c hba_file=/run/xanode-tls/pg_hba.conf -c password_encryption=scram-sha-256
