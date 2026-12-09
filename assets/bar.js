
(() => {
  // Bar height in physical pixels: divide by the page scale so the bar
  // stays 44 physical pixels tall on scaled displays.
  const H = Math.round(44 / (window.devicePixelRatio || 1));
  const MONO = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAAFYklEQVR4nO1ZPYwTRxT+3sx4vfYZKxFw0unQnQR1yqBElCkosKhIJAsJuYQGWTp+CjoQBZGcABESJUInrghVBEQRVEhu6JIUiYJSYJ0MxXG+A593vZ6dl8Je5+zd9d3ZvgNLfNJoVzu7M/PNm/fNm7fAJ3xYUP+DXC5Hly9fFo1GY08GkE6nUalU+PTp02ZPOvzY0LXAq1evaH5+nq9fv35wenr6K2Y2zByy0JjBlmWJlZWVysWLF39nZiIi3kkDKrgplUoCgJ/JZL6Ynp7+xZjdt6gxBrZtQ2v9M4DvHjx4IAHonbSh+h9YluW2Wi2f29htC2ittSKioR1OBDcnTpwAADSbzSkikswsAMg9Kt1xDE3g8ePHAADLst4zMxChUB8jQhZwXfczIgKAiZC1kAVs217rWGBos+4lQhZoNBqfCyGACbFAV4UCC6TT6fcdCaWOJSJBRAbAdjRbjjbEwegSmJmZAQAYY7rPOr4QPSopRcdSA6G1xqCJGBXdwR45cgQAUKvVNAD4vh/3jUkkEqLRaPwopSyjPcM9y42IwMzs+35mZmbmp2Qyuc/3faZBMzIqgWq1CgDY2NjwpJQwxkR2xsxs2zbevHnztFQq/bpVB4uLi98T0b6xjbgPoZ1YSklCiNjlw8wQQiCVSu27ffu2WllZUQcOHOjZ/t+9e0fZbJaXl5ezuzHrmxEiEKzXuHUbPDfGmPPnz+uFhQVcvXq1h0Aul6NHjx7xuXPnYtfhuDARWj8Inwh8aIR8YLsgIsrn88JxHJHP53smQmtN+XyejTECbYkNNr1+hzYADDOjWCyK1dVVUSwWYyf15s2boehgaALM7C0tLRkAXtw7Fy5ccACklFICCG+MzGwppSCEEJ3BxbYVh6EJGGNmC4XCXDKZVMzco0LB0bBWq2Vd1/1XSpnRWoc2Mmb2jTHKdd3GnTt35j3PE0QUqVytVgvMXL106VJPXzsmQETS8zxkMplbhw8f/iHmNZZSkuu6taWlpS+ePXu2euzYMSqXyz3afPToUfXixQt/cXHx27m5uX+azaZGdOzEUkpaXl7+BkD53r17slAo+EMRANp7gZRSKaUiv2dmKKVgjFGHDh3yAJhyuRx679q1a/7x48f9bDbbsm3bApAQQoQ2vqA9pVSI3NAqxMzwfZ+jimmDmdnU63UBgDqOTpvLkydPBAAyxpAxho0xvtaa+4sxxmit2bKskI+MJKMUg6AKAFmWxQA4n88z2krULbOzs8E9Nn8X0R6EEOQ4Tgr4P3IemcAegpgZU1NTGwDw+vXrbsWkEGAAqNfrU/0Vk0KAACCdTm/0V4yykfkD0oBBUmxHWbZB3QEgx3HS/RVDy6ht21LK6OMuMyORSKDZbB7UWo/jPEAAoJRy+yuGIWASiYRYW1v7jZn/ACCIiDfnUomIpZTUbDbfE5EDACdPnhzlYMxERK1WawroVaEdE2BmVkrB87xbN27c2PJIOS4wM4IwY7MKDb2ElFLZu3fvqrdv36r9+/dHrvWXL1+iVCqNww8IACzLavZXjOTEZ8+e1QsLC7hy5cq4nDW2OwDkeV6yv2KiZDTKiSeFABMRPM9LAxMcSti2XQcmOJRwXTcDbE9GmYg4KjfU2X13I9nJcW13AlJOpVKhYC6OQBCzB3nO7pWZFdD+QTcudNKYxMwqKmHcOaLCcRy7v65LoFgs+gCwvr7+Z6PR+JKIROfMKpnZEJEQQhjf90kpRVrrvwGgVCoNnX17/vy5DwDVavXp+vr618xs4nKyUkpUKpW/AODhw4cT8e9iW4hke+bMmS1/Sty/f3+7Pzi2RC6Xo1OnTm0pKIVCYWx9fsK48B+kJbGaeWhIbAAAAABJRU5ErkJggg==";
  const LOGO = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAAFfUlEQVR4nO1ZzW8bRRT/vdnZdeLETtLSQwE1ICFUhfbSHqAXQsSdA9KaUw/9A0DiUIkDwtkDEuJAqYqEypELUrYnBEJ8VGmQeukNUF1oRUFV1YBK2zQf/ljPvMfBdhLv2nFiO2kt9SeNZrWz82bevJnfe28WeIJHC4q/EIAwN6eAcI+m4ANXrwoFAe/RgI8X1i0gAiKC/Pz2qQOTT429ogyYhBMW6icMKUmlHLV4b/XWsTPnfxERIiLZiQzdeAhzvgJCuy+dOnpo38TXsLb/M46DGRgZAUc2BJDD7KwDwOxEhI6/GNVuGZXIsrBAkmekzzAqirRDVOxWgGo8+H6tXq7yCBQ5IqIAOLtZBFKvN+bRtQJhnXQyWq2ABQDt9ur3BQkLPIzsOJQCAQNBawkLjHnOEpjRi1n3EgkLPKhUJ+DsrQV62asbNNqwwJC3wixgIsIWjExgJmyLs51OH+yI+GNYV6BuAChT0UoMlNitJbspBdUwYPs1lGoVIr1McWtsWMD3gTDEuYljJp19FswW1GJgAdjxhtTkYuHMy0t/XDbKdRRs03ZzAAiTVMWOHt4/dm7Y0xlrrRD1n9k2FKjXF9OT0ZD3NIRty8FEIDqdxl/Z7I//vP/ud50GWP3w9MdQlBHb215vh4QnnrCGtEQQaR1KiACaNY6YpcxX+by+BOjXYu4/s7hIKwcPyt3bhSzR7nrzhAIGgAK1jSIEAINQhuKZIDDT+XkEwYyJfUMEyHnf3/WAaiC4fis8UeBRI3EGtg1FhHxe3cVdhXy+aSFyhQJhakru37ihADAgjBqBxQ8Wo5YVIJ+HuoqCyufbL2oQJKODrhUgpghBwAUgirc1KPm96clS6chbw3A9pVEFKDY3th48Fy6UCgJwgDAhqxO6VEAgtvLM8Xc+PUTpjBYxTSzkmSpF2pU3H97Jfh6t/olSaZSrtpa0Nsuxmkgv2WLx4mcnJk1Jq4rLrZmrDGRK+s5MsNA01o4VIIJjK2Xosf1nRzPjn6yzbcNpE0ACSWmX/iu+8ODVH749ev2bj+7D9wlh2OTa/akpHRYK9rcvT/gnDo1cN2VjACcZOwmJo4mu345eB3B5bs53crnQdqVATaBAaVeDvNb9RaBcD8xGjz8/GQFgXLiQ+Gxu9iVLuYLdn9HV4bTjGWbXUclwQwRQLsFzKaFc1ywkYiHWSMvClsUaIWauLN9XAAgffFCrN5UvfrqpAJBlIRgRZtiqEYkXy8JcFUlrTpyRHmiUACJqWYB6TaRTwwJAMDtbqzeVFw+ONp4BAoGkpUQAUIpotSzDwEbk3KMCewoSEYylnTWg+c5wMBQgCIhwr2hH4k2DoYCAIIJs3QKb0bUjE4Gl9jlb7VKMdnbL1hY1C1BxjdPxpq5pVA+POMpp010EykuhWl47YCqp3vOBugVSGuV4UzcKsHJTqnzv3+8h9lcCKSIS5k3GIBHleGQqxZW17M1S7d1WFwCd835SRCVDI0AzC+1YAREIuS6ksnb28uk3OqaUfQHVnRlqaeJmFurBE3vZ6fl5jb+h8VybvX4JWIhla63RIXGrb6Ehz6nEm3o4xGQXZmbMdH4eC6e2M8keUD/E5cim4k0DRaOtDvFgKAAIEaFYVWlggEOJTAqrwCCGEqiFEisVjALbo1EBkaDF1WL9J9xuXHZK/bI4IZuoZoLskCSCuXYK1Po0nkTWa2Gu9enjT0Bmh0BELNCOSjpuERCUwmoJQ4mJxl8cz59PKzcz5UCUsGvJVh0LYgeirEss1pJ2UsTVyu9XgpPLdRldWaSxLPNnpseHx81hxyg2nLi5AAC4Grh2K7p2Mriy3OjXzZiPHVpq6/tzHYOTMMwx+rQKAlA453cklFwu7NuYT9Av/A+7LYHoRkxLmAAAAABJRU5ErkJggg==";
  const CSS = `
    pi-web-app { top: ${H}px !important; height: calc(100dvh - ${H}px) !important; }
    #piw-bar {
      position: fixed; top: 0; left: 0; right: 0; height: ${H}px;
      z-index: 2147483647; display: flex; align-items: center;
      padding: 0 0 0 12px; background: var(--pi-bg, #f7f1e6);
      color: var(--pi-text, #15131b);
      font: 12.5px/1 var(--pi-font, system-ui, sans-serif);
      user-select: none; -webkit-user-select: none;
    }
    #piw-bar .piw-logo { width: 18px; height: 18px; flex: none; display: block; }
    #piw-bar .piw-spacer { flex: 1; }
    #piw-ctlwrap {
      position: absolute; left: 50%; top: 50%;
      transform: translate(-50%, -50%);
    }
    #piw-ctl {
      display: flex; align-items: center; height: 24px; padding: 0 9px;
      border: none; border-radius: 6px; cursor: pointer;
      background: transparent;
      color: inherit; font: inherit; white-space: nowrap;
    }
    #piw-ctl:hover { background: color-mix(in srgb, var(--pi-text) 10%, transparent); }
    #piw-ctl.piw-muted { opacity: .7; }
    #piw-label .piw-name {
      font-weight: 500;
      color: color-mix(in srgb, var(--pi-text, #15131b) 82%, transparent);
    }
    #piw-label .piw-speed {
      color: color-mix(in srgb, var(--pi-text, #15131b) 60%, transparent);
    }
    #piw-menu {
      display: none; position: absolute; top: calc(100% + 6px);
      left: 0; width: 100%; box-sizing: border-box; padding: 4px;
      background: #fff; color: #202124;
      border-radius: 8px;
      box-shadow: 0 4px 16px rgba(60, 64, 67, .16), 0 1px 3px rgba(60, 64, 67, .10);
      z-index: 1;
    }
    #piw-menu.show { display: block; }
    #piw-menu button {
      display: block; width: 100%; text-align: left;
      font: 400 13px/1.35 var(--pi-font, system-ui, sans-serif);
      color: #202124; background: transparent; border: none; border-radius: 6px;
      padding: 5px 10px; cursor: pointer; white-space: nowrap;
    }
    #piw-menu button:hover { background: #f1f3f4; }
    .piw-wbtn {
      width: 46px; height: ${H}px; border: none; border-radius: 0;
      background: transparent; color: inherit; cursor: default; display: flex;
      align-items: center; justify-content: center; padding: 0; flex: none;
      opacity: .8; margin: 0;
    }
    .piw-wbtn:hover { background: color-mix(in srgb, var(--pi-text) 10%, transparent); opacity: 1; }
    .piw-wbtn.piw-close:hover { background: #c42b1c; color: #fff; }
    .piw-wbtn svg { width: 11px; height: 11px; stroke: currentColor; stroke-width: 1; fill: none; }
  `;
  const BAR_HTML =
    '<img class="piw-logo" alt="" src="' + LOGO + '">' +
    '<div id="piw-ctlwrap">' +
    '<button id="piw-ctl" title="basalt: выбор модели">' +
      '<span id="piw-label">basalt…</span>' +
    '</button>' +
    '<div id="piw-menu">' +
      '<button data-act="restart">Restart</button>' +
      '<button data-act="stop">Stop</button>' +
      '<button data-act="monitor">Monitoring</button>' +
    '</div>' +
    '</div>' +
    '<span class="piw-spacer"></span>' +
    '<button class="piw-wbtn" id="piw-min" title="Свернуть"><svg viewBox="0 0 10 10"><path d="M0 5h10"/></svg></button>' +
    '<button class="piw-wbtn" id="piw-max" title="Развернуть/восстановить"><svg viewBox="0 0 10 10"><rect x=".5" y=".5" width="9" height="9"/></svg></button>' +
    '<button class="piw-wbtn piw-close" id="piw-close" title="Свернуть в трей"><svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10"/></svg></button>';

  let state = null;

  // Host channel: tauri core JS is not exposed to remote pages, but the
  // IPC internals are; window operations go through core plugin commands,
  // app data through the two app commands below. Errors surface in the bar
  // label so a permission wall is visible instead of silent.
  const HOST = "__STATE_ORIGIN__";
  const internals = () => window.__TAURI_INTERNALS__;
  const win = (cmd, args) =>
    internals().invoke("plugin:window|" + cmd, Object.assign({ label: "main" }, args || {}));
  const host = async (m) => {
    try {
      if (m === "max") await fetch(HOST + "/max");
      else if (m === "min") await win("minimize");
      else if (m === "hide") await fetch(HOST + "/hide");
      else if (m === "start") await fetch(HOST + "/start");
      else if (m === "stop") await fetch(HOST + "/stop");
      else if (m === "monitor") await fetch(HOST + "/monitor");
      else if (m === "dragstart") await win("start_dragging");
      else if (m.startsWith("switch:")) {
        await fetch(HOST + "/switch?pack=" + encodeURIComponent(m.slice(7)));
      }
      else throw new Error("unknown " + m);
    } catch (e) {
      const l = document.getElementById("piw-label");
      const msg = "ERR " + (e && e.message ? e.message : e);
      if (l) l.textContent = msg;
    }
  };
  const fmtSpeed = (s) => (s == null ? "—" : s >= 100 ? s.toFixed(0) : s.toFixed(1));

  // Everything DOM-side happens here: the initialization script runs at
  // document-creation time, when head/body do not exist yet.
  function boot() {
    const css = document.createElement("style");
    css.textContent = CSS;
    document.head.appendChild(css);

    const bar = document.createElement("div");
    bar.id = "piw-bar";
    bar.innerHTML = BAR_HTML;
    document.body.appendChild(bar);

    const $ = (id) => document.getElementById(id);

    // Label spans are built once; render() only writes what changed.
    const label = $("piw-label");
    label.innerHTML =
      '<span class="piw-name"></span><span class="piw-speed"></span>';
    const nameEl = label.querySelector(".piw-name");
    const speedEl = label.querySelector(".piw-speed");
    const logo = bar.querySelector(".piw-logo");
    let prevName = null;
    let prevSpeed = null;
    let prevMuted = null;
    let prevOk = null;

    function render() {
      if (!state) return;
      const ctl = $("piw-ctl");
      let name = "basalt";
      let speed = "остановлен";
      let muted = false;
      if (state.running && !state.loading && state.loaded) {
        name = state.model || "?";
        speed = state.speed
          ? fmtSpeed(state.speed) + " tok/s" + (state.generating ? "" : " · idle")
          : "idle";
      } else if (state.loading) {
        speed = "загрузка модели…";
      } else if (state.running && !state.loaded) {
        speed = "не загружен";
        muted = true;
      } else {
        muted = true;
      }
      if (state.launch_error) {
        speed = state.launch_error;
        muted = true;
      }
      if (name !== prevName) { nameEl.textContent = name; prevName = name; }
      const speedText = " · " + speed;
      if (speedText !== prevSpeed) { speedEl.textContent = speedText; prevSpeed = speedText; }
      if (muted !== prevMuted) {
        ctl.classList.toggle("piw-muted", muted);
        prevMuted = muted;
      }
      const ok = state.running && !state.loading && state.loaded;
      if (ok !== prevOk) {
        logo.src = ok ? LOGO : MONO;
        prevOk = ok;
      }
    }

    // Click on the model zone opens the engine menu.
    const menu = $("piw-menu");
    const closeMenu = () => menu.classList.remove("show");
    $("piw-ctl").onclick = (e) => {
      e.stopPropagation();
      // Inactive engine: the click is a launch attempt, not a menu.
      const active = state && (state.running || state.loading);
      if (!active) {
        host("start");
        return;
      }
      menu.classList.toggle("show");
    };
    menu.addEventListener("click", (e) => {
      const act = e.target.dataset && e.target.dataset.act;
      if (!act) return;
      closeMenu();
      if (act === "restart" && state) host("switch:" + state.cfg_pack);
      else if (act === "stop") host("stop");
      else if (act === "monitor") host("monitor");
    });
    document.addEventListener("click", (e) => {
      if (!menu.contains(e.target) && e.target.id !== "piw-ctl") closeMenu();
    });
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") closeMenu();
    });
    $("piw-min").onclick = () => host("min");
    $("piw-max").onclick = () => host("max");
    $("piw-close").onclick = () => host("hide");

    // Drag: the bar background hands the press to Windows' modal move loop
    // through the tauri window plugin, so the composited surface travels
    // with the frame at system cadence.
    // Drag is gated on movement: a press that never moves stays a click (so
    // double click reaches the page), while a real drag hands over to the
    // system modal move loop as soon as the pointer leaves the threshold.
    // The loop is entered at the current pointer position, so the window
    // does not jump.
    let dragPending = null;
    const dragMove = (e) => {
      if (!dragPending) return;
      const dx = e.clientX - dragPending.x;
      const dy = e.clientY - dragPending.y;
      if (dx * dx + dy * dy > 25) {
        dragPending = null;
        window.removeEventListener("mousemove", dragMove, true);
        window.removeEventListener("mouseup", dragEnd, true);
        host("dragstart");
      }
    };
    const dragEnd = () => {
      dragPending = null;
      window.removeEventListener("mousemove", dragMove, true);
      window.removeEventListener("mouseup", dragEnd, true);
    };
    bar.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      if (e.target.closest("#piw-ctl, .piw-wbtn, #piw-confirm")) return;
      e.preventDefault();
      dragPending = { x: e.clientX, y: e.clientY };
      window.addEventListener("mousemove", dragMove, true);
      window.addEventListener("mouseup", dragEnd, true);
    });

    // Double click on empty bar space toggles maximize/restore, like the
    // native caption does.
    bar.addEventListener("dblclick", (e) => {
      if (e.target.closest("#piw-ctl, .piw-wbtn, #piw-confirm")) return;
      host("max");
    });

    let polling = false;
    async function poll() {
      if (polling || document.hidden) return;
      polling = true;
      try {
        const r = await fetch(HOST + "/state");
        state = await r.json();
        render();
      } catch (e) {
        /* server not up yet */
      } finally {
        polling = false;
      }
    }
    poll();
    setInterval(poll, 1000);
    document.addEventListener("visibilitychange", poll);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})();
