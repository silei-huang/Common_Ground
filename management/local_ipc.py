"""Bounded, mutually authenticated one-request local management connections."""
import hashlib
import hmac
import os
import socket
import struct

MAX_MESSAGE = 65536
NONCE_SIZE = 32
TAG_SIZE = 32
_DOMAIN = b'common-ground-local-ipc-v1\0'


class AuthenticationError(ValueError):
    pass


def _tag(secret, label, instance, client_nonce, server_nonce, payload=b''):
    return hmac.new(secret, _DOMAIN + label + instance + client_nonce + server_nonce + payload,
                    hashlib.sha256).digest()


def _receive_exact(conn, size):
    chunks = bytearray()
    while len(chunks) < size:
        chunk = conn.recv(size - len(chunks))
        if not chunk:
            raise AuthenticationError('truncated management message')
        chunks.extend(chunk)
    return bytes(chunks)


def _send_frame(conn, payload):
    if len(payload) > MAX_MESSAGE:
        raise ValueError('management message too large')
    conn.sendall(struct.pack('!I', len(payload)) + payload)


def _read_frame(conn):
    length = struct.unpack('!I', _receive_exact(conn, 4))[0]
    if length > MAX_MESSAGE:
        raise AuthenticationError('management message too large')
    return _receive_exact(conn, length)


def client_request(port, instance, secret, payload, *, timeout=5):
    if len(instance) != 16 or len(secret) != 32 or not 1 <= port <= 65535:
        raise ValueError('invalid management endpoint')
    if len(payload) > MAX_MESSAGE - TAG_SIZE:
        raise ValueError('management message too large')
    client_nonce = os.urandom(NONCE_SIZE)
    with socket.create_connection(('127.0.0.1', port), timeout=timeout) as conn:
        conn.settimeout(timeout)
        conn.sendall(client_nonce)
        server_nonce = _receive_exact(conn, NONCE_SIZE)
        proof = _receive_exact(conn, TAG_SIZE)
        expected = _tag(secret, b'server\0', instance, client_nonce, server_nonce)
        if not hmac.compare_digest(proof, expected):
            raise AuthenticationError('management server authentication failed')
        _send_frame(conn, _tag(secret, b'request\0', instance, client_nonce, server_nonce, payload) + payload)
        reply = _read_frame(conn)
        if len(reply) < TAG_SIZE:
            raise AuthenticationError('invalid management response')
        expected = _tag(secret, b'response\0', instance, client_nonce, server_nonce, reply[TAG_SIZE:])
        if not hmac.compare_digest(reply[:TAG_SIZE], expected):
            raise AuthenticationError('management response authentication failed')
        return reply[TAG_SIZE:]


def server_request(conn, instance, secret, handler, *, timeout=5):
    if len(instance) != 16 or len(secret) != 32:
        raise ValueError('invalid management endpoint')
    conn.settimeout(timeout)
    client_nonce = _receive_exact(conn, NONCE_SIZE)
    server_nonce = os.urandom(NONCE_SIZE)
    conn.sendall(server_nonce + _tag(secret, b'server\0', instance, client_nonce, server_nonce))
    request = _read_frame(conn)
    if len(request) < TAG_SIZE:
        raise AuthenticationError('invalid management request')
    payload = request[TAG_SIZE:]
    expected = _tag(secret, b'request\0', instance, client_nonce, server_nonce, payload)
    if not hmac.compare_digest(request[:TAG_SIZE], expected):
        raise AuthenticationError('management client authentication failed')
    result = handler(payload)
    if len(result) > MAX_MESSAGE - TAG_SIZE:
        raise ValueError('management response too large')
    _send_frame(conn, _tag(secret, b'response\0', instance, client_nonce, server_nonce, result) + result)
