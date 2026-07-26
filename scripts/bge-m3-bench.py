import argparse
import json
import os
import statistics
import time

import numpy as np
import onnxruntime as ort
from tokenizers import Tokenizer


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
    parser = argparse.ArgumentParser()
    parser.add_argument("--model", required=True)
    parser.add_argument("--tokenizer", required=True)
    parser.add_argument("--batch-size", type=int, default=1)
    parser.add_argument("--runs", type=int, default=12)
    parser.add_argument("--intra-op-threads", type=int, default=8)
    args = parser.parse_args()

    tokenizer = Tokenizer.from_file(args.tokenizer)
    texts = [
        "You AI uses local-first memory with explicit user consent.",
        "阿洛娜会在用户授权后理解屏幕内容，并保护隐私。",
        "Long-term memories must be traceable, correctable, and removable.",
        "代码代理只在授权工作区内执行，并对高风险操作请求确认。",
    ]
    texts = (texts * ((args.batch_size + len(texts) - 1) // len(texts)))[: args.batch_size]
    input_ids, attention_mask, token_type_ids = encode_batch(tokenizer, texts)

    session_options = ort.SessionOptions()
    session_options.intra_op_num_threads = args.intra_op_threads
    session_load_start = time.perf_counter()
    session = ort.InferenceSession(
        args.model,
        session_options,
        providers=["CPUExecutionProvider"],
    )
    session_load_ms = (time.perf_counter() - session_load_start) * 1000
    input_names = {item.name for item in session.get_inputs()}
    inputs = {"input_ids": input_ids, "attention_mask": attention_mask}
    if "token_type_ids" in input_names:
        inputs["token_type_ids"] = token_type_ids

    for _ in range(3):
        session.run(None, inputs)

    durations_ms = []
    output = None
    for _ in range(args.runs):
        start = time.perf_counter()
        output = session.run(None, inputs)
        durations_ms.append((time.perf_counter() - start) * 1000)

    hidden = output[0]
    mask = attention_mask[..., None]
    pooled = (hidden * mask).sum(axis=1) / np.maximum(mask.sum(axis=1), 1)
    normalized = pooled / np.maximum(np.linalg.norm(pooled, axis=1, keepdims=True), 1e-12)
    print(
        json.dumps(
            {
                "provider": session.get_providers(),
                "batchSize": args.batch_size,
                "sequenceLength": int(input_ids.shape[1]),
                "embeddingDimension": int(normalized.shape[1]),
                "intraOpThreads": args.intra_op_threads,
                "sessionLoadMs": round(session_load_ms, 2),
                "runs": args.runs,
                "latencyMs": {
                    "min": round(min(durations_ms), 2),
                    "median": round(statistics.median(durations_ms), 2),
                    "max": round(max(durations_ms), 2),
                },
                "normalizedVectorNorm": round(float(np.linalg.norm(normalized[0])), 6),
            },
            ensure_ascii=False,
        )
    )


if __name__ == "__main__":
    main()
