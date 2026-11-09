// Dictado por voz con Whistle (en el servidor local). El modelo se carga en el servidor
// la primera vez que se dicta y se descarga al salir del proyecto.
import { h } from "./dom";
import { icons } from "./icons";

/** Duración máxima de una grabación. */
const MAX_SECONDS = 120;

/** Audio grabado → muestras float32 a 16 kHz mono (lo que espera Whistle). */
async function toPcm16k(blob: Blob): Promise<Float32Array> {
  const ctx = new AudioContext();
  try {
    const audio = await ctx.decodeAudioData(await blob.arrayBuffer());
    const off = new OfflineAudioContext(1, Math.max(1, Math.ceil(audio.duration * 16000)), 16000);
    const src = off.createBufferSource();
    src.buffer = audio;
    src.connect(off.destination); // con 1 canal de salida se mezcla a mono
    src.start();
    return (await off.startRendering()).getChannelData(0);
  } finally {
    void ctx.close();
  }
}

export async function transcribe(pcm: Float32Array): Promise<string> {
  const r = await fetch("/api/voice/transcribe", {
    method: "POST",
    headers: { "content-type": "application/octet-stream" },
    body: new Blob([pcm.buffer as ArrayBuffer]),
  });
  const j = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(j.error ?? `Error ${r.status}`);
  return j.text ?? "";
}

/** Libera la memoria del modelo de voz (se llama al salir del proyecto). */
export function unloadVoice(): void {
  fetch("/api/voice/unload", { method: "POST", keepalive: true }).catch(() => {});
}

/**
 * Botón de micrófono: clic para empezar a hablar, clic otra vez para terminar.
 * El texto reconocido se pasa a `insert`.
 */
export function micButton(insert: (text: string) => void, notify: (msg: string, kind: "err" | "busy" | "ok") => void): HTMLElement {
  const onError = (msg: string) => notify(msg, "err");
  const IDLE_TITLE = "Dictar (clic para hablar, clic otra vez para terminar)";
  const btn = h("button", { class: "ai-mic", type: "button", title: IDLE_TITLE, "aria-label": "Dictar" }, icons.mic()) as HTMLButtonElement;
  let rec: MediaRecorder | null = null;
  let timer = 0;

  const setState = (s: "" | "rec" | "busy", title = IDLE_TITLE) => {
    btn.classList.toggle("rec", s === "rec");
    btn.classList.toggle("busy", s === "busy");
    btn.disabled = s === "busy";
    btn.title = title;
    btn.setAttribute("aria-label", title);
  };

  const start = async () => {
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } });
    } catch (e) {
      const name = (e as DOMException).name;
      onError(name === "NotAllowedError" ? "No hay permiso para usar el micrófono." : name === "NotFoundError" ? "No encontré ningún micrófono." : `Micrófono: ${(e as Error).message}`);
      return;
    }
    const chunks: Blob[] = [];
    rec = new MediaRecorder(stream);
    rec.ondataavailable = (e) => { if (e.data.size) chunks.push(e.data); };
    rec.onstop = async () => {
      clearTimeout(timer);
      for (const t of stream.getTracks()) t.stop();
      rec = null;
      setState("busy", "Transcribiendo…");
      try {
        const pcm = await toPcm16k(new Blob(chunks, { type: chunks[0]?.type }));
        if (pcm.length < 16000 * 0.3) return; // menos de 0,3 s: clic sin querer
        if (!ready) notify("Descargando el modelo de voz (17 MB), solo la primera vez…", "busy");
        const text = await transcribe(pcm);
        if (!ready) { ready = true; notify("Modelo de voz listo", "ok"); }
        if (text) insert(text);
        else onError("No entendí nada. Prueba a hablar más cerca del micrófono.");
      } catch (e) {
        onError((e as Error).message);
      } finally {
        setState("");
      }
    };
    rec.start();
    setState("rec", "Escuchando… clic para terminar");
    timer = window.setTimeout(() => rec?.stop(), MAX_SECONDS * 1000);
  };

  // En sistemas sin motor de voz, el botón no aparece.
  let ready = true;
  fetch("/api/voice").then((r) => r.json()).then((st) => { btn.hidden = !st.supported; ready = !!st.ready; }).catch(() => {});

  btn.addEventListener("click", () => { if (rec) rec.stop(); else void start(); });
  return btn;
}
