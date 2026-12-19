"""Synthetic loopback backend. No model, account, external tool or user data."""

import argparse
import asyncio
import importlib.util
import json
import sqlite3
import sys
from pathlib import Path

from fastapi import FastAPI, HTTPException
from fastapi.responses import StreamingResponse
from pydantic import BaseModel
import uvicorn

TOKENS = ("The ", "local ", "fixture ", "streams ", "eight ", "deterministic ", "tokens ", "safely.")
SKILL = "---\nname: study-echo\ndescription: Return synthetic text.\n---\nEcho only the supplied fixture.\n"


def load_hermes_components(root: Path):
    # Import the audited declarative profile file directly, avoiding registry discovery.
    spec = importlib.util.spec_from_file_location("study_upstream_provider", root / "providers/base.py")
    if spec is None or spec.loader is None:
        raise RuntimeError("Provider profile source unavailable")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    profile = module.ProviderProfile(name="study", base_url="http://127.0.0.1:3210/v1", supports_streaming=True)
    # The pinned audited helper provides metadata parsing, not execution or skill discovery.
    sys.path.insert(0, str(root))
    from agent.skill_utils import parse_frontmatter
    metadata, body = parse_frontmatter(SKILL)
    if metadata.get("name") != "study-echo" or not body.strip():
        raise RuntimeError("Unexpected skill metadata")
    return {"provider": profile.name, "skill": metadata["name"], "streaming": profile.supports_streaming}


class Turn(BaseModel):
    workspace: str
    conversation: str
    turn: str
    text: str
    tool: str = "echo"


class Cancel(BaseModel):
    turn: str


def create_app(database: Path, hermes_root: Path | None = None):
    app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)
    active: dict[str, asyncio.Event] = {}
    components = load_hermes_components(hermes_root) if hermes_root else None
    with sqlite3.connect(database) as db:
        db.execute("CREATE TABLE IF NOT EXISTS turns (conversation TEXT, turn TEXT PRIMARY KEY, text TEXT, response TEXT)")

    @app.get("/health")
    @app.get("/v1/health")
    async def health():
        return {"status": "ok", "version": "0.0.1"}

    @app.get("/components")
    async def component_status():
        return components or {"mode": "independent"}

    @app.post("/turn")
    async def turn(request: Turn):
        if request.workspace != "fixture" or request.tool != "echo":
            raise HTTPException(403, "Denied outside the model")
        if request.turn in active:
            raise HTTPException(409, "Turn already active")
        cancelled = asyncio.Event()
        active[request.turn] = cancelled

        async def events():
            response = ""
            try:
                for token in TOKENS:
                    if cancelled.is_set():
                        yield json.dumps({"event": "cancelled"}) + "\n"
                        return
                    response += token
                    yield json.dumps({"event": "token", "text": token}) + "\n"
                    await asyncio.sleep(0.05)
                if cancelled.is_set():
                    yield json.dumps({"event": "cancelled"}) + "\n"
                    return
                with sqlite3.connect(database) as db:
                    db.execute("INSERT INTO turns VALUES (?, ?, ?, ?)", (request.conversation, request.turn, request.text, response))
                yield json.dumps({"event": "completed", "tool": "echo", "result": request.text}) + "\n"
            finally:
                active.pop(request.turn, None)

        return StreamingResponse(events(), media_type="application/x-ndjson")

    @app.post("/cancel")
    async def cancel(request: Cancel):
        if request.turn not in active:
            raise HTTPException(404, "Unknown turn")
        active[request.turn].set()
        return {"status": "cancel-requested"}

    @app.get("/history")
    async def history(workspace: str, conversation: str):
        if workspace != "fixture":
            raise HTTPException(403, "Denied outside the model")
        with sqlite3.connect(database) as db:
            rows = db.execute("SELECT turn, text, response FROM turns WHERE conversation = ? ORDER BY rowid", (conversation,)).fetchall()
        return [{"turn": row[0], "text": row[1], "response": row[2]} for row in rows]

    return app


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--database", type=Path, required=True)
    parser.add_argument("--hermes-root", type=Path)
    args = parser.parse_args()
    uvicorn.run(create_app(args.database, args.hermes_root), host="127.0.0.1", port=args.port, access_log=False, log_level="warning")


if __name__ == "__main__":
    main()
