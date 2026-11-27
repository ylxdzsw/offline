mod ai;
mod game;
mod wasm_abi {
    include!("../wasm_abi.rs");
}

use ai::{SearchConfig, SearchResult};
use game::{BoardKind, Move, Outcome, P1, P2, Position};
use serde_json::{Value, json};
use wasm_abi::{DispatchError, DispatchResult};

fn field<'a>(request: &'a Value, name: &str) -> Result<&'a Value, DispatchError> {
    request
        .get(name)
        .ok_or_else(|| DispatchError::new(format!("request is missing {name:?}")))
}

fn unsigned(request: &Value, name: &str) -> Result<u64, DispatchError> {
    field(request, name)?
        .as_u64()
        .ok_or_else(|| DispatchError::new(format!("{name:?} must be an unsigned integer")))
}

fn side(request: &Value, name: &str) -> Result<u8, DispatchError> {
    match unsigned(request, name)? {
        value if value == u64::from(P1) => Ok(P1),
        value if value == u64::from(P2) => Ok(P2),
        _ => Err(DispatchError::new(format!("{name:?} is not a valid side"))),
    }
}

fn position(request: &Value) -> Result<Position, DispatchError> {
    let values = field(request, "board")?
        .as_array()
        .ok_or("board must be an array")?;
    let board: Result<Vec<u8>, _> = values
        .iter()
        .map(|value| {
            value
                .as_u64()
                .filter(|piece| *piece <= u64::from(P2))
                .map(|piece| piece as u8)
                .ok_or("board contains an invalid cell")
        })
        .collect();
    Position::from_slice(&board?).map_err(DispatchError::from)
}

fn move_json(mv: &Move) -> Value {
    json!({
        "from": mv.from,
        "to": mv.to,
        "path": mv.path,
    })
}

fn outcome_json(outcome: Outcome) -> Value {
    match outcome {
        Outcome::Playing => json!({"ended": false, "winner": null, "reason": "playing"}),
        Outcome::Win(winner) => json!({"ended": true, "winner": winner, "reason": "goal"}),
        Outcome::Blocked(winner) => json!({"ended": true, "winner": winner, "reason": "blocked"}),
        Outcome::Repetition => json!({"ended": true, "winner": null, "reason": "repetition"}),
    }
}

fn search_json(result: SearchResult) -> Value {
    json!({
        "move": result.selected.as_ref().map(move_json),
        "score": result.score,
        "selectedScore": result.selected_score,
        "depth": result.depth,
        "nodes": result.nodes,
    })
}

fn dispatch(request: Value) -> DispatchResult {
    let operation = field(&request, "op")?
        .as_str()
        .ok_or("op must be a string")?;
    match operation {
        "initialBoard" | "geometry" => {
            let size_name = request
                .get("size")
                .and_then(Value::as_str)
                .unwrap_or("standard");
            let kind = BoardKind::from_str(size_name)?;
            if operation == "initialBoard" {
                Ok(json!(Position::initial(kind).board()))
            } else {
                let spec = kind.spec();
                let edges: Vec<_> = spec
                    .adj
                    .iter()
                    .enumerate()
                    .flat_map(|(i, row)| {
                        row[..3]
                            .iter()
                            .filter(|&&j| j != game::NONE)
                            .map(move |&j| (i, j))
                    })
                    .collect();
                Ok(
                    json!({"rank": spec.rank, "points": spec.points, "edges": edges, "pieces": spec.n_pieces}),
                )
            }
        }
        "legalMoves" => {
            let pos = position(&request)?;
            let turn = side(&request, "side")?;
            Ok(Value::Array(
                pos.legal_moves(turn).iter().map(move_json).collect(),
            ))
        }
        "applyMove" => {
            let pos = position(&request)?;
            let turn = side(&request, "side")?;
            // A turn is identified by its endpoints. The route is derived, not trusted.
            let requested = field(&request, "move")?;
            let from = unsigned(requested, "from")?;
            let to = unsigned(requested, "to")?;
            let mv = pos
                .legal_moves(turn)
                .into_iter()
                .find(|mv| u64::from(mv.from) == from && u64::from(mv.to) == to)
                .ok_or("illegal move")?;
            Ok(json!(pos.apply_legal(mv.from, mv.to).board()))
        }
        "positionKey" => {
            let pos = position(&request)?;
            let turn = side(&request, "side")?;
            Ok(json!(pos.position_key(turn)))
        }
        "status" => {
            let pos = position(&request)?;
            let turn = side(&request, "turn")?;
            let repetitions = request
                .get("repetitions")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(u64::from(u8::MAX)) as u8;
            Ok(outcome_json(pos.outcome(turn, repetitions)))
        }
        "search" => {
            let pos = position(&request)?;
            let turn = side(&request, "side")?;
            let positions = request.get("positions").map_or(Ok(Vec::new()), |values| {
                values
                    .as_array()
                    .ok_or_else(|| DispatchError::new("positions must be an array"))?
                    .iter()
                    .map(|value| Ok((position(value)?, side(value, "side")?)))
                    .collect::<Result<Vec<_>, DispatchError>>()
            })?;
            let config = SearchConfig {
                node_budget: request
                    .get("nodeBudget")
                    .and_then(Value::as_u64)
                    .unwrap_or(180_000)
                    .min(u64::from(u32::MAX)) as u32,
                max_depth: request
                    .get("maxDepth")
                    .and_then(Value::as_u64)
                    .unwrap_or(6)
                    .min(u64::from(u8::MAX)) as u8,
                root_band: request
                    .get("rootBand")
                    .and_then(Value::as_i64)
                    .unwrap_or(20)
                    .clamp(0, i64::from(i32::MAX)) as i32,
                seed: request.get("seed").and_then(Value::as_u64).unwrap_or(0),
                time_budget_ms: request
                    .get("timeBudget")
                    .and_then(Value::as_f64)
                    .unwrap_or(1_200.0)
                    .clamp(0.0, 10_000.0),
            };
            Ok(search_json(ai::search(pos, turn, &positions, config)))
        }
        _ => Err(DispatchError::new(format!(
            "unknown chinesecheckers operation {operation:?}"
        ))),
    }
}

wasm_abi::export_json_abi!(dispatch);
