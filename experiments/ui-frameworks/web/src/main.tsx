import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import Markdown from "react-markdown";
import highlight from "rehype-highlight";
import fixture from "../../fixture.json";
import preview from "../../preview.png";
import "./styles.css";

type Scenario = { count: number; rate: number; rich: boolean; mode: string };
type Tauri = {
  core: {
    invoke: <T>(name: string, args?: Record<string, unknown>) => Promise<T>;
  };
};
const tauri = (window as Window & { __TAURI__?: Tauri }).__TAURI__;
const health = "http://127.0.0.1:3210/v1/health";
const defaults: Scenario = { count: 100, rate: 0, rich: false, mode: "idle" };

function Study({ scenario }: { scenario: Scenario }) {
  const generate = () =>
    Array.from(
      { length: scenario.count },
      (_, index) =>
        `Message ${index + 1}. ${scenario.rich ? fixture.rich : fixture.normal}`,
    );
  const [messages, setMessages] = useState(generate);
  const [selected, setSelected] = useState(0);
  const [status, setStatus] = useState("Checking");
  const [draft, setDraft] = useState("");
  const [stream, setStream] = useState("");
  const [streamRate, setStreamRate] = useState(scenario.rate);
  const [streamEpoch, setStreamEpoch] = useState(0);
  const [dark, setDark] = useState(true);
  const [settings, setSettings] = useState(false);
  const [offset, setOffset] = useState(0);
  const [height, setHeight] = useState(500);
  const viewport = useRef<HTMLDivElement>(null);
  const rowHeight = scenario.rich ? 220 : 96;
  const first = Math.max(0, Math.floor(offset / rowHeight) - 2);
  const last = Math.min(
    messages.length,
    Math.ceil((offset + height) / rowHeight) + 2,
  );

  async function refresh() {
    try {
      const result = await fetch(health, {
        signal: AbortSignal.timeout(3000),
        credentials: "omit",
        cache: "no-store",
      });
      const body = await result.json();
      setStatus(
        result.ok && body.status === "ok"
          ? `Online · ${body.version}`
          : "Offline",
      );
    } catch {
      setStatus("Offline");
    }
  }
  useEffect(() => {
    if (
      !scenario.rate &&
      scenario.mode !== "scroll" &&
      scenario.mode !== "resize"
    )
      return;
    const intervals: number[] = [];
    let previous = 0;
    let lastWrite = performance.now();
    let frame = 0;
    function sample(now: number) {
      if (previous) intervals.push(now - previous);
      previous = now;
      if (now - lastWrite >= 1000 && intervals.length) {
        const sorted = [...intervals].sort((a, b) => a - b);
        const percentile = (p: number) =>
          sorted[Math.round((sorted.length - 1) * p)];
        void tauri?.core.invoke("benchmark_metrics", {
          metrics: {
            intervals: sorted.length,
            p50_ms: percentile(0.5),
            p95_ms: percentile(0.95),
            max_ms: sorted[sorted.length - 1],
          },
        });
        lastWrite = now;
      }
      frame = requestAnimationFrame(sample);
    }
    frame = requestAnimationFrame(sample);
    return () => cancelAnimationFrame(frame);
  }, [scenario.rate, scenario.mode]);
  useEffect(() => {
    void refresh();
    const timer = setInterval(() => {
      if (!document.hidden) void refresh();
    }, 5000);
    const node = viewport.current;
    const observer = new ResizeObserver(() =>
      setHeight(node?.clientHeight ?? 500),
    );
    if (node) observer.observe(node);
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        void tauri?.core.invoke("benchmark_ready");
      }),
    );
    return () => {
      clearInterval(timer);
      observer.disconnect();
    };
  }, []);
  useEffect(() => {
    if (!streamRate) return;
    let sent = 0;
    const start = performance.now();
    const timer = setInterval(() => {
      if (document.hidden) return;
      const count = Math.min(
        60000,
        Math.floor(((performance.now() - start) / 1000) * streamRate),
      );
      if (count > sent) {
        let text = "";
        for (let i = sent; i < count; i++)
          text += fixture.tokens[i % fixture.tokens.length];
        sent = count;
        setStream((value) => value + text);
      }
    }, 16);
    return () => clearInterval(timer);
  }, [streamRate, streamEpoch]);
  useEffect(() => {
    if (scenario.mode === "scroll" || scenario.mode === "resize") {
      const start = performance.now();
      const timer = setInterval(() => {
        if (viewport.current)
          viewport.current.scrollTop =
            (((performance.now() - start) / 1000) * 480) %
            Math.max(1, messages.length * rowHeight);
      }, 16);
      return () => clearInterval(timer);
    }
    if (scenario.mode === "switch" || scenario.mode === "clear") {
      let cycle = 0;
      const timer = setInterval(() => {
        cycle++;
        if (scenario.mode === "clear") setMessages([]);
        else {
          setSelected(cycle % fixture.conversations.length);
          setMessages(generate());
        }
      }, 2000);
      return () => clearInterval(timer);
    }
  }, [scenario.mode, messages.length, rowHeight]);
  function choose(index: number) {
    setSelected(index);
    setMessages(generate());
    setOffset(0);
    if (viewport.current) viewport.current.scrollTop = 0;
  }
  function send() {
    if (!draft.trim()) return;
    setMessages((list) => [...list, draft]);
    setDraft("");
    setStream("");
    setStreamRate(50);
    setStreamEpoch((value) => value + 1);
  }
  return (
    <main className={dark ? "dark" : "light"}>
      <header>
        <strong>Xanode · UI study</strong>
        <span role="status">{status}</span>
        <button onClick={refresh}>Refresh</button>
        <button onClick={() => setSettings(!settings)}>Settings</button>
      </header>
      {settings && (
        <section className="settings">
          <label>
            <input
              type="checkbox"
              checked={dark}
              onChange={(event) => setDark(event.target.checked)}
            />{" "}
            Dark theme
          </label>
          <button
            onClick={() => {
              setMessages([]);
              setStream("");
              setStreamRate(0);
            }}
          >
            Clear conversations
          </button>
        </section>
      )}
      <div className="layout">
        <aside>
          <h2>Conversations</h2>
          {fixture.conversations.map((name, i) => (
            <button
              key={name}
              onClick={() => choose(i)}
              aria-pressed={selected === i}
            >
              {name}
            </button>
          ))}
        </aside>
        <section className="chat">
          <h2>{fixture.conversations[selected]}</h2>
          <div
            className="history"
            ref={viewport}
            onScroll={(event) => setOffset(event.currentTarget.scrollTop)}
          >
            <div
              style={{
                height: messages.length * rowHeight,
                position: "relative",
              }}
            >
              {messages.slice(first, last).map((text, index) => (
                <article
                  key={first + index}
                  style={{
                    position: "absolute",
                    top: (first + index) * rowHeight,
                    height: rowHeight,
                    width: "100%",
                  }}
                >
                  <strong>
                    {(first + index) % 2 === 0 ? "You" : "Assistant"}
                  </strong>
                  <Markdown rehypePlugins={[highlight]}>{text}</Markdown>
                  {scenario.rich && (
                    <img
                      src={preview}
                      width="96"
                      height="48"
                      alt="Synthetic preview"
                    />
                  )}
                </article>
              ))}
            </div>
          </div>
          <strong>Assistant response</strong>
          <div className="stream">{stream}</div>
          <form
            onSubmit={(event) => {
              event.preventDefault();
              send();
            }}
          >
            <input
              aria-label="Message"
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
            />
            <button type="submit">Send</button>
          </form>
        </section>
      </div>
    </main>
  );
}

const root = document.getElementById("root");
if (!root) throw new Error("Missing root");
const renderer = createRoot(root);
void (
  tauri?.core.invoke<Scenario>("benchmark_scenario") ??
  Promise.resolve(defaults)
).then((scenario) => renderer.render(<Study scenario={scenario} />));
