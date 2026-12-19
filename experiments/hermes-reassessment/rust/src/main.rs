use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    convert::Infallible,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{net::TcpListener, sync::mpsc};
use tokio_stream::wrappers::ReceiverStream;

const TOKENS: [&str; 8] = [
    "The ",
    "local ",
    "fixture ",
    "streams ",
    "eight ",
    "deterministic ",
    "tokens ",
    "safely.",
];

#[derive(Clone)]
struct App {
    db: PathBuf,
    active: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
}
#[derive(Deserialize)]
struct Turn {
    workspace: String,
    conversation: String,
    turn: String,
    text: String,
    tool: String,
}
#[derive(Deserialize)]
struct Cancel {
    turn: String,
}
#[derive(Deserialize)]
struct History {
    workspace: String,
    conversation: String,
}

async fn health() -> Json<Value> {
    Json(json!({"status":"ok","version":"0.0.1"}))
}

async fn turn(State(app): State<App>, Json(turn): Json<Turn>) -> Response {
    if turn.workspace != "fixture" || turn.tool != "echo" {
        return StatusCode::FORBIDDEN.into_response();
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut active = app.active.lock().unwrap();
        if active.contains_key(&turn.turn) {
            return StatusCode::CONFLICT.into_response();
        }
        active.insert(turn.turn.clone(), cancel.clone());
    }
    let (sender, receiver) = mpsc::channel::<Result<Bytes, Infallible>>(2);
    tokio::spawn(async move {
        let mut response = String::new();
        for token in TOKENS {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            response.push_str(token);
            if sender
                .send(Ok(Bytes::from(format!(
                    "{}\n",
                    json!({"event":"token","text":token})
                ))))
                .await
                .is_err()
            {
                cancel.store(true, Ordering::Release);
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let terminal = if cancel.load(Ordering::Acquire) {
            json!({"event":"cancelled"})
        } else {
            let result = Connection::open(&app.db).and_then(|db| {
                db.execute(
                    "INSERT INTO turns VALUES (?, ?, ?, ?)",
                    params![turn.conversation, turn.turn, turn.text, response],
                )
            });
            if result.is_ok() {
                json!({"event":"completed","tool":"echo","result":turn.text})
            } else {
                json!({"event":"error"})
            }
        };
        let _ = sender.send(Ok(Bytes::from(format!("{terminal}\n")))).await;
        app.active.lock().unwrap().remove(&turn.turn);
    });
    Response::builder()
        .header("content-type", "application/x-ndjson")
        .body(Body::from_stream(ReceiverStream::new(receiver)))
        .unwrap()
}

async fn cancel(State(app): State<App>, Json(request): Json<Cancel>) -> Response {
    if let Some(flag) = app.active.lock().unwrap().get(&request.turn) {
        flag.store(true, Ordering::Release);
        Json(json!({"status":"cancel-requested"})).into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn history(State(app): State<App>, Query(request): Query<History>) -> Response {
    if request.workspace != "fixture" {
        return StatusCode::FORBIDDEN.into_response();
    }
    let result = (|| -> rusqlite::Result<Vec<Value>> {
        let db = Connection::open(&app.db)?;
        let mut statement = db.prepare(
            "SELECT turn, text, response FROM turns WHERE conversation = ? ORDER BY rowid",
        )?;
        statement.query_map([request.conversation], |row| Ok(json!({"turn":row.get::<_,String>(0)?,"text":row.get::<_,String>(1)?,"response":row.get::<_,String>(2)?})))?.collect()
    })();
    match result {
        Ok(rows) => Json(json!(rows)).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let port: u16 = args[1].parse().expect("valid port");
    let db = PathBuf::from(&args[2]);
    Connection::open(&db).unwrap().execute("CREATE TABLE IF NOT EXISTS turns (conversation TEXT, turn TEXT PRIMARY KEY, text TEXT, response TEXT)", []).unwrap();
    let app = App {
        db,
        active: Arc::new(Mutex::new(HashMap::new())),
    };
    let router = Router::new()
        .route("/health", get(health))
        .route("/v1/health", get(health))
        .route("/turn", post(turn))
        .route("/cancel", post(cancel))
        .route("/history", get(history))
        .with_state(app);
    axum::serve(
        TcpListener::bind(("127.0.0.1", port)).await.unwrap(),
        router,
    )
    .await
    .unwrap();
}
