"""Exercise the actual portable launcher against isolated local processes."""

import argparse
import http.server
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import threading
import time
import urllib.request


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--desktop", type=Path, required=True)
    args = parser.parse_args()
    desktop = args.desktop.resolve()
    with tempfile.TemporaryDirectory(prefix="xanode-launch-") as temporary:
        data = Path(temporary)
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            port = probe.getsockname()[1]
        origin = f"http://127.0.0.1:{port}"
        config = data / "core.toml"
        config.write_text(f'bind = "127.0.0.1:{port}"\n', encoding="utf-8")
        selected = data / "desktop-server.txt"
        selected.write_text(origin, encoding="utf-8")
        token_path = data / "core-management-token"
        env = dict(os.environ, XANODE_CONFIG=str(config), XANODE_DATA_DIR=str(data),
                   XANODE_DESKTOP_SERVER_FILE=str(selected))

        def launch(expected):
            # A detached Windows Core can inherit a pipe handle from its launcher.
            # Use a fixture file so the parent's wait never depends on pipe EOF.
            output = data / "launcher-output.log"
            with output.open("ab") as log:
                result = subprocess.run([str(desktop), "--check-core"], env=env, timeout=60,
                                        stdin=subprocess.DEVNULL, stdout=log, stderr=log)
            assert result.returncode == expected, output.read_text(errors="replace")

        def request(path, token=None):
            headers = {"Authorization": f"Bearer {token}"} if token else {}
            return urllib.request.urlopen(urllib.request.Request(origin + path, headers=headers,
                method="POST" if token else "GET"), timeout=5)

        def stop():
            if not token_path.is_file():
                return
            try:
                with request("/v1/local/stop", token_path.read_text()) as response:
                    assert response.status == 204
            except OSError:
                return
            for _ in range(100):
                try:
                    with socket.create_connection(("127.0.0.1", port), timeout=.2):
                        pass
                except OSError:
                    time.sleep(.5)
                    return
                time.sleep(.1)
            raise RuntimeError("Fixture Core did not stop")

        try:
            launch(0)
            with request("/v1/build") as response:
                current = json.load(response)
            assert current["managed"] and current["service"] == "xanode-core"
            original_token = token_path.read_text()
            launch(0)
            assert token_path.read_text() == original_token, "Compatible Core was replaced"
            stop()

            class Fixture(http.server.BaseHTTPRequestHandler):
                managed = False
                identified = False

                def log_message(self, *_):
                    pass

                def do_GET(self):
                    if self.identified and self.path == "/v1/build":
                        payload = json.dumps({"service":"xanode-core", "version":current["version"] if self.managed else "0.0.1",
                                              "build":"fixture", "managed":self.managed}).encode()
                        self.send_response(200)
                        self.send_header("Content-Length", str(len(payload)))
                        self.end_headers()
                        self.wfile.write(payload)
                    else:
                        self.send_error(404)

                def do_POST(self):
                    if self.managed and self.headers.get("Authorization") == "Bearer fixture-token":
                        self.send_response(204)
                        self.end_headers()
                        threading.Thread(target=self.server.shutdown).start()
                    else:
                        self.send_error(403)

            def fixture():
                server = http.server.HTTPServer(("127.0.0.1", port), Fixture)
                def serve():
                    with server:
                        server.serve_forever(poll_interval=.05)
                thread = threading.Thread(target=serve)
                thread.start()
                return server, thread

            server, thread = fixture()
            try:
                launch(1)
                assert thread.is_alive(), "Unknown listener was stopped"
            finally:
                server.shutdown()
                thread.join()

            Fixture.identified = True
            Fixture.managed = True
            token_path.write_text("fixture-token", encoding="utf-8")
            (data / "core-version").write_text("0.0.1", encoding="utf-8")
            server, thread = fixture()
            try:
                launch(0)
                thread.join(timeout=5)
                assert not thread.is_alive(), "Managed same-version fixture was not stopped"
                with request("/v1/build") as response:
                    assert json.load(response)["version"] == current["version"]
                assert token_path.read_text() != "fixture-token"
                assert len(list((data / "upgrade-backups").glob("*.sqlite"))) == 1
            finally:
                if thread.is_alive():
                    server.shutdown()
                    thread.join()
        finally:
            stop()
        print("Launcher smoke passed: fresh, reuse, unknown port conflict, managed different build, verified upgrade backup.")


if __name__ == "__main__":
    main()
