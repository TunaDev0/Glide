import { useCallback, useEffect, useRef, useState } from "react";
import * as ipc from "./ipc";
import { demoApi } from "./demo";
import type { Snapshot } from "./types";

/**
 * Subscribes to runtime snapshots. The listener is registered before the first
 * fetch so no revision emitted during startup is lost; snapshots are applied
 * only when their revision is newer than the current one.
 */

export interface GlideState {
  snapshot: Snapshot | null;
  ready: boolean;
  transportError: string | null;
  actions: typeof ipc.glide;
}

export function useGlide(): GlideState {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [ready, setReady] = useState(false);
  const [transportError, setTransportError] = useState<string | null>(null);
  const revisionRef = useRef(-1);

  const apply = useCallback((incoming: Snapshot) => {
    setSnapshot((previous) => {
      if (previous && incoming.revision < revisionRef.current) {
        return previous;
      }
      // Prefer the previous snapshot on identical revisions to avoid flicker.
      if (previous && incoming.revision === previous.revision) {
        return previous;
      }
      revisionRef.current = incoming.revision;
      return incoming;
    });
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;

    if (ipc.backendKind === "tauri") {
      ipc
        .onSnapshot((next) => apply(next))
        .then((fn) => {
          if (cancelled) {
            fn();
          } else {
            unlisten = fn;
          }
        })
        .catch((err: unknown) => {
          if (!cancelled) setTransportError(String(err));
        });
      ipc
        .getSnapshot()
        .then((initial) => {
          if (!cancelled) {
            apply(initial);
            setReady(true);
          }
        })
        .catch((err: unknown) => {
          if (!cancelled) {
            setTransportError(String(err));
            setReady(true);
          }
        });
    } else {
      demoApi
        .onSnapshot((next) => apply(next))
        .then((fn) => {
          if (cancelled) {
            fn();
          } else {
            unlisten = fn;
          }
        });
      demoApi
        .getSnapshot()
        .then((initial) => {
          if (!cancelled) {
            apply(initial);
            setReady(true);
          }
        });
    }

    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, [apply]);

  const actions = ipc.backendKind === "tauri" ? ipc.glide : (demoApi as unknown as typeof ipc.glide);

  return { snapshot, ready, transportError, actions };
}
