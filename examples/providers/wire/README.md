# Provider wire examples

**Who this is for:** someone who wants to see how the engine decodes what the OpenAI and Anthropic
APIs send over the network, without a network.

This folder holds eight recorded reply streams, four per provider, in the format each provider
sends. This page explains what a wire stream is, replays three of them with
`brainiac provider wire-replay`, and lists what each file demonstrates. The command is offline: it
reads a file where a live call would read a connection.

## Terms

| Term | Meaning |
|---|---|
| Wire format | The bytes a provider sends. Both providers stream their reply as server-sent events. |
| Server-sent events (SSE) | A text format for a stream: blocks of `event:` and `data:` lines separated by an empty line. A `.sse` file here is one complete stream. |
| Decoder | The engine code that reads one provider's events: one for the OpenAI Responses API, one for the Anthropic Messages API. |
| Normalized response | The result of decoding, in the engine's own format (`brainiac-provider/v1`). It is the same shape for both providers. |
| Route | Which provider and model the request was for. The route chooses the decoder. |
| Structured reply | The one tool the routes here offer a model: a way to return a reply as typed JSON. Calling it runs nothing. |

## Why these files are authored and not captured

**These streams were written by hand for the engine's tests. They are not recordings of a real
provider.** They follow the providers' published stream formats and contain no account data, no
credential and no customer text. The model name `test-model` is a fixture name.

Authored files can cover the cases that matter and that a live capture would rarely produce on
demand: a rate limit, a reply that ends incomplete, a tool call whose arguments arrive in pieces.
The tests also cut these streams at arbitrary byte positions, so a decoder cannot depend on where
the network happens to split the data.

What the files prove is that the decoders handle these streams. They do not prove that a provider
sends exactly this today. That needs the live acceptance test, which has not been run (BRC-030 and
BRC-031 are implemented, not verified).

## The files

Use the files with `openai-` in the name with `../openai-route.json`, and those with `anthropic-`
with `../anthropic-route.json`.

| File | What the stream contains | Normalized result | Exit code |
|---|---|---|---|
| `openai-text.sse` | A reply as plain text that holds a refusal in the engine's reply format. | `termination: completed`, `reply.refusal`, usage 11 in and 9 out | 0 |
| `openai-tools.sse` | A call of the `structured_reply` tool, and an opaque reasoning item before it. | `termination: tool_calls`, one entry in `calls`, one in `reasoning` | 0 |
| `openai-rate-limit.sse` | An error event. | `termination: failed`, `error: rate_limited` | 3 |
| `openai-incomplete.sse` | A reply that ended with the event `response.incomplete`. | `termination: failed`, `error: invalid_request` | 3 |
| `anthropic-text.sse` | A reply as plain text that holds a refusal. | `termination: completed`, `reply.refusal`, usage 23 in and 9 out | 0 |
| `anthropic-tools.sse` | Ordinary text, then a call of the `structured_reply` tool. | `termination: tool_calls`, one entry in `calls` | 0 |
| `anthropic-rate-limit.sse` | An error event. | `termination: failed`, `error: rate_limited` | 3 |
| `anthropic-truncated.sse` | A reply that stopped with the stop reason `max_tokens`. | `termination: failed`, `error: invalid_request` | 3 |

## Try it

Run from the repository root. `--request` is the question the reply answers, `--route` selects the
decoder, and `--config` gives the limits a stream must stay within.

**1. A text reply from the OpenAI format.**

```console
$ brainiac provider wire-replay --file examples/providers/wire/openai-text.sse \
    --request examples/providers/request.json --route examples/providers/openai-route.json \
    --config examples/providers/http-options.json
{
  "calls": [],
  "error": null,
  "outputBytes": 410,
  "reply": {
    "refusal": {
      "reason": "No authorized operation — ação"
    }
  },
  "request": "4fe778dd97153582d872ec412cd90bd8f74e48c898c1f695222d3cd721e34114",
  "route": {
    "model": "test-model",
    "provider": "openai",
    "tools": [
      "structured_reply"
    ]
  },
  "schema": "brainiac-provider/v1",
  "termination": "completed",
  "usage": {
    "costMicrounits": null,
    "currency": null,
    "inputTokens": 11,
    "outputTokens": 9
  }
}
```

The stream has eight events. The engine reduced them to one response: a refusal, with the token
counts the stream reported. Cost is `null` because the stream carries no price.

**2. A tool call.**

```console
$ brainiac provider wire-replay --file examples/providers/wire/openai-tools.sse \
    --request examples/providers/request.json --route examples/providers/openai-route.json \
    --config examples/providers/http-options.json
{
  "calls": [
    {
      "id": "call_fixture",
      "reply": {
        "refusal": {
          "reason": "No authorized operation — ação"
        }
      },
      "tool": "structured_reply"
    }
  ],
  "error": null,
  "outputBytes": 663,
  "reasoning": [
    {
      "beforeCall": 0,
      "encryptedContent": "opaque-fixture-ciphertext",
      "id": "rs_fixture"
    }
  ],
  "reply": null,
  …
  "schema": "brainiac-provider/v1",
  "termination": "tool_calls",
  "usage": {
…
```

The model called `structured_reply`, and the call's arguments were decoded into a typed reply.
That is all a tool call can be here: data in `calls`. The `reasoning` entry is kept as the
provider sent it, unread (`encryptedContent`), so that it can be returned to the provider in a
follow-up request.

**3. A rate limit from the Anthropic format.**

```console
$ brainiac provider wire-replay --file examples/providers/wire/anthropic-rate-limit.sse \
    --request examples/providers/request.json --route examples/providers/anthropic-route.json \
    --config examples/providers/http-options.json
{
  "calls": [],
  "error": "rate_limited",
  "outputBytes": 211,
  "reply": null,
  "request": "4fe778dd97153582d872ec412cd90bd8f74e48c898c1f695222d3cd721e34114",
  "route": {
    "model": "test-model",
    "provider": "anthropic",
    "tools": [
      "structured_reply"
    ]
  },
  "schema": "brainiac-provider/v1",
  "termination": "failed",
  "usage": {
    "costMicrounits": null,
    "currency": null,
    "inputTokens": null,
    "outputTokens": null
  }
}
$ echo $?
3
```

The provider's error became one of the engine's error classes, `rate_limited`. The provider's own
message text is not passed on. Exit code 3: the command worked and the response is a failure.

## What can go wrong

**The route does not match the stream.** An Anthropic stream decoded with the OpenAI route:

```console
$ brainiac provider wire-replay --file examples/providers/wire/anthropic-text.sse \
    --request examples/providers/request.json --route examples/providers/openai-route.json \
    --config examples/providers/http-options.json
{
  "error": "provider_sequence_missing",
  "schema": "brainiac-diagnostic/v1"
}
```

The OpenAI decoder requires a sequence number on every event, and an Anthropic event has none.

| Code | Exit | Cause | What to do |
|---|---|---|---|
| `provider_sequence_missing` | 2 | An event lacks the sequence number the OpenAI format requires. Usually the wrong route. | Use the route of the stream's provider. |
| `invalid_provider_http_options` | 2 | A value in the `--config` file is outside its range: `maxOutputTokens` 128 to 32768, `maxWireBytes` 1024 to 1048576, `maxWireEvents` 1 to 4096. | Use `../http-options.json` or stay within the ranges. |
| `"termination": "failed"` | 3 | The stream ended with an error or was cut off. | Read `error`. |

A stream that breaks the format in another way (an event after the end, a block that never
closes, content that does not match what was announced) is refused with a code that starts with
`provider_`, exit code 2. A broken stream never yields a partial response.

**Read next:** [provider examples](../README.md) for budgets and the egress policy, and
[providers](../../../docs/engine/providers.md) for the two connectors and what the live commands
do.
