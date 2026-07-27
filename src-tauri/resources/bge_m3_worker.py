import json
import sys

import numpy as np
import onnxruntime as ort
from tokenizers import Tokenizer

MAX_TEXTS = 8
MAX_TEXT_CHARS = 8_256
MAX_TOKENS = 8_192


def fail(message: str) -> None:
    print(json.dumps({"error": message}, ensure_ascii=False))
    raise SystemExit(0)


def encode_batch(tokenizer: Tokenizer, texts: list[str]) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    encodings = tokenizer.encode_batch(texts)
    max_length = max(len(encoding.ids) for encoding in encodings)
    input_ids = np.zeros((len(encodings), max_length), dtype=np.int64)
    attention_mask = np.zeros((len(encodings), max_length), dtype=np.int64)
    token_type_ids = np.zeros((len(encodings), max_length), dtype=np.int64)
    for row, encoding in enumerate(encodings):
        length = len(encoding.ids)
        input_ids[row, :length] = encoding.ids
        attention_mask[row, :length] = encoding.attention_mask
        token_type_ids[row, :length] = encoding.type_ids
    return input_ids, attention_mask, token_type_ids


def main() -> None:
    if len(sys.argv) != 3 or sys.argv[1] != "--model-root":
        fail("worker arguments are invalid")

    try:
        request = json.load(sys.stdin)
    except (json.JSONDecodeError, OSError):
        fail("worker input is invalid")

    texts = request.get("texts")
    if not isinstance(texts, list) or not 1 <= len(texts) <= MAX_TEXTS:
        fail("text batch size is invalid")
    if any(not isinstance(text, str) or not text.strip() or len(text) > MAX_TEXT_CHARS for text in texts):
        fail("embedding text is invalid")

    model_root = sys.argv[2]
    tokenizer = Tokenizer.from_file(f"{model_root}/bge-m3/tokenizer.json")
    tokenizer.enable_truncation(max_length=MAX_TOKENS)
    input_ids, attention_mask, token_type_ids = encode_batch(tokenizer, texts)

    options = ort.SessionOptions()
    options.intra_op_num_threads = 8
    session = ort.InferenceSession(
        f"{model_root}/bge-m3/onnx/model_int8.onnx",
        options,
        providers=["CPUExecutionProvider"],
    )
    inputs = {"input_ids": input_ids, "attention_mask": attention_mask}
    if "token_type_ids" in {item.name for item in session.get_inputs()}:
        inputs["token_type_ids"] = token_type_ids
    hidden = session.run(None, inputs)[0]
    mask = attention_mask[..., None]
    pooled = (hidden * mask).sum(axis=1) / np.maximum(mask.sum(axis=1), 1)
    normalized = pooled / np.maximum(np.linalg.norm(pooled, axis=1, keepdims=True), 1e-12)
    print(
        json.dumps(
            {
                "dimension": int(normalized.shape[1]),
                "embeddings": normalized.astype(np.float32).tolist(),
            },
            ensure_ascii=False,
            separators=(",", ":"),
        )
    )


if __name__ == "__main__":
    try:
        main()
    except Exception:
        fail("embedding worker failed")
