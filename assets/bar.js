
(() => {
  // The initialization script runs in every frame of the webview, including
  // the stats iframe and any iframe a page embeds. The bar belongs to the
  // top document only; a subframe opened by the monitoring tab carries the
  // pi-web palette in its URL hash and paints itself with it here.
  if (window.self !== window.top) {
    statsTheme();
    return;
  }

  // The basalt stats page colors everything off a handful of :root tokens
  // (--basalt-*, --fg*, --line*, --accent); overriding those plus the two
  // hardcoded translucent bars re-skins the whole page. The theme arrives
  // as #piw-theme=<json> in the frame URL, set by the top document.
  function statsTheme() {
    let raw = (/piw-theme=([^&]+)/.exec(location.hash) || [])[1];
    if (raw) {
      // Keep the palette for basalt's own page links: Console / Requests /
      // Chat are real paths, so the hash dies when the frame follows them.
      try { sessionStorage.setItem("piw-theme", raw); } catch (e) {}
    } else {
      try { raw = sessionStorage.getItem("piw-theme"); } catch (e) {}
    }
    if (!raw) return;
    let t;
    try { t = JSON.parse(decodeURIComponent(raw)); } catch (e) { return; }
    const safe = (s) => String(s == null ? "" : s).replace(/[;{}<>@]/g, "");
    const css =
      ":root{color-scheme:" + safe(t.sc) + ";" +
      "--basalt-950:" + safe(t.bg) + ";--basalt-900:" + safe(t.surf) + ";" +
      "--basalt-800:" + safe(t.sel) + ";--basalt-700:" + safe(t.hov) + ";" +
      "--basalt-500:" + safe(t.fg3) + ";--basalt-300:" + safe(t.fg2) + ";" +
      "--bg:" + safe(t.bg) + ";--surface:" + safe(t.surf) + ";--raised:" + safe(t.hov) + ";" +
      "--line:" + safe(t.line) + ";--line-soft:" + safe(t.lineS) + ";" +
      "--fg:" + safe(t.fg) + ";--fg-2:" + safe(t.fg2) + ";--fg-3:" + safe(t.fg3) + ";" +
      "--accent:" + safe(t.acc) + ";--accent-line:" + safe(t.accB) + ";" +
      (t.font ? "--font-sans:" + safe(t.font) + ";" : "") +
      (t.mono ? "--font-mono:" + safe(t.mono) + ";" : "") +
      "}" +
      ".top{background:color-mix(in srgb," + safe(t.bg) + " 97%,transparent);}" +
      ".tail{background:color-mix(in srgb," + safe(t.bg) + " 94%,transparent);}" +
      // Rules whose darks are hardcoded hexes instead of tokens: the model
      // picker (.pp), the lock screen, the chat rail and the share view
      // overlays. Remap them onto the themed tokens.
      ".pp{background:var(--bg);}" +
      ".pp .fld{background:color-mix(in srgb, var(--surface) 90%, var(--fg));}" +
      "body.locked .top{background:var(--bg);}" +
      ".lock{background:var(--bg);}" +
      ".lock .inp{background:var(--surface);border-color:var(--line);}" +
      ".lock .foot{background:var(--bg);border-top-color:var(--line-soft);}" +
      "#chat .bb th,#chat .bb code,#chat .cc,#chat .tr{background:var(--surface);}" +
      "#chat .tch .ti{background:var(--bg);}" +
      ".shr .bs .btn,.shr .bs .btn.q{background:var(--bg);}" +
      ".shr .sc2{background:linear-gradient(to left, var(--surface) 0, var(--surface) 62%, transparent 100%);}";
    const style = document.createElement("style");
    style.textContent = css;
    // Gate the first paint: without it the page paints basalt's dark
    // default between the first paint and the DOMContentLoaded re-append
    // (the early style sits before app.css's <link> and loses the cascade).
    // While gated the tab's own themed background shows through.
    const gate = document.createElement("style");
    gate.textContent = "html{visibility:hidden}";
    const start = () => {
      document.head.appendChild(style);
      if (document.readyState === "loading") document.head.appendChild(gate);
    };
    if (document.head) start();
    else {
      const mo = new MutationObserver(() => {
        if (document.head) { mo.disconnect(); start(); }
      });
      mo.observe(document, { childList: true, subtree: true });
    }
    // Re-append on DOMContentLoaded: app.css's <link> is parsed by then,
    // so the theme lands at the end of head, always wins the cascade, and
    // the gate lifts in the same tick.
    document.addEventListener("DOMContentLoaded", () => {
      document.head.appendChild(style);
      gate.remove();
    }, { once: true });
  }

  // Bar height in physical pixels: divide by the page scale so the bar
  // stays 44 physical pixels tall on scaled displays.
  const H = Math.round(44 / (window.devicePixelRatio || 1));
  const MONO = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAAFYklEQVR4nO1ZPYwTRxT+3sx4vfYZKxFw0unQnQR1yqBElCkosKhIJAsJuYQGWTp+CjoQBZGcABESJUInrghVBEQRVEhu6JIUiYJSYJ0MxXG+A593vZ6dl8Je5+zd9d3ZvgNLfNJoVzu7M/PNm/fNm7fAJ3xYUP+DXC5Hly9fFo1GY08GkE6nUalU+PTp02ZPOvzY0LXAq1evaH5+nq9fv35wenr6K2Y2zByy0JjBlmWJlZWVysWLF39nZiIi3kkDKrgplUoCgJ/JZL6Ynp7+xZjdt6gxBrZtQ2v9M4DvHjx4IAHonbSh+h9YluW2Wi2f29htC2ittSKioR1OBDcnTpwAADSbzSkikswsAMg9Kt1xDE3g8ePHAADLst4zMxChUB8jQhZwXfczIgKAiZC1kAVs217rWGBos+4lQhZoNBqfCyGACbFAV4UCC6TT6fcdCaWOJSJBRAbAdjRbjjbEwegSmJmZAQAYY7rPOr4QPSopRcdSA6G1xqCJGBXdwR45cgQAUKvVNAD4vh/3jUkkEqLRaPwopSyjPcM9y42IwMzs+35mZmbmp2Qyuc/3faZBMzIqgWq1CgDY2NjwpJQwxkR2xsxs2zbevHnztFQq/bpVB4uLi98T0b6xjbgPoZ1YSklCiNjlw8wQQiCVSu27ffu2WllZUQcOHOjZ/t+9e0fZbJaXl5ezuzHrmxEiEKzXuHUbPDfGmPPnz+uFhQVcvXq1h0Aul6NHjx7xuXPnYtfhuDARWj8Inwh8aIR8YLsgIsrn88JxHJHP53smQmtN+XyejTECbYkNNr1+hzYADDOjWCyK1dVVUSwWYyf15s2boehgaALM7C0tLRkAXtw7Fy5ccACklFICCG+MzGwppSCEEJ3BxbYVh6EJGGNmC4XCXDKZVMzco0LB0bBWq2Vd1/1XSpnRWoc2Mmb2jTHKdd3GnTt35j3PE0QUqVytVgvMXL106VJPXzsmQETS8zxkMplbhw8f/iHmNZZSkuu6taWlpS+ePXu2euzYMSqXyz3afPToUfXixQt/cXHx27m5uX+azaZGdOzEUkpaXl7+BkD53r17slAo+EMRANp7gZRSKaUiv2dmKKVgjFGHDh3yAJhyuRx679q1a/7x48f9bDbbsm3bApAQQoQ2vqA9pVSI3NAqxMzwfZ+jimmDmdnU63UBgDqOTpvLkydPBAAyxpAxho0xvtaa+4sxxmit2bKskI+MJKMUg6AKAFmWxQA4n88z2krULbOzs8E9Nn8X0R6EEOQ4Tgr4P3IemcAegpgZU1NTGwDw+vXrbsWkEGAAqNfrU/0Vk0KAACCdTm/0V4yykfkD0oBBUmxHWbZB3QEgx3HS/RVDy6ht21LK6OMuMyORSKDZbB7UWo/jPEAAoJRy+yuGIWASiYRYW1v7jZn/ACCIiDfnUomIpZTUbDbfE5EDACdPnhzlYMxERK1WawroVaEdE2BmVkrB87xbN27c2PJIOS4wM4IwY7MKDb2ElFLZu3fvqrdv36r9+/dHrvWXL1+iVCqNww8IACzLavZXjOTEZ8+e1QsLC7hy5cq4nDW2OwDkeV6yv2KiZDTKiSeFABMRPM9LAxMcSti2XQcmOJRwXTcDbE9GmYg4KjfU2X13I9nJcW13AlJOpVKhYC6OQBCzB3nO7pWZFdD+QTcudNKYxMwqKmHcOaLCcRy7v65LoFgs+gCwvr7+Z6PR+JKIROfMKpnZEJEQQhjf90kpRVrrvwGgVCoNnX17/vy5DwDVavXp+vr618xs4nKyUkpUKpW/AODhw4cT8e9iW4hke+bMmS1/Sty/f3+7Pzi2RC6Xo1OnTm0pKIVCYWx9fsK48B+kJbGaeWhIbAAAAABJRU5ErkJggg==";
  const LOGO = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAAFfUlEQVR4nO1ZzW8bRRT/vdnZdeLETtLSQwE1ICFUhfbSHqAXQsSdA9KaUw/9A0DiUIkDwtkDEuJAqYqEypELUrYnBEJ8VGmQeukNUF1oRUFV1YBK2zQf/ljPvMfBdhLv2nFiO2kt9SeNZrWz82bevJnfe28WeIJHC4q/EIAwN6eAcI+m4ANXrwoFAe/RgI8X1i0gAiKC/Pz2qQOTT429ogyYhBMW6icMKUmlHLV4b/XWsTPnfxERIiLZiQzdeAhzvgJCuy+dOnpo38TXsLb/M46DGRgZAUc2BJDD7KwDwOxEhI6/GNVuGZXIsrBAkmekzzAqirRDVOxWgGo8+H6tXq7yCBQ5IqIAOLtZBFKvN+bRtQJhnXQyWq2ABQDt9ur3BQkLPIzsOJQCAQNBawkLjHnOEpjRi1n3EgkLPKhUJ+DsrQV62asbNNqwwJC3wixgIsIWjExgJmyLs51OH+yI+GNYV6BuAChT0UoMlNitJbspBdUwYPs1lGoVIr1McWtsWMD3gTDEuYljJp19FswW1GJgAdjxhtTkYuHMy0t/XDbKdRRs03ZzAAiTVMWOHt4/dm7Y0xlrrRD1n9k2FKjXF9OT0ZD3NIRty8FEIDqdxl/Z7I//vP/ud50GWP3w9MdQlBHb215vh4QnnrCGtEQQaR1KiACaNY6YpcxX+by+BOjXYu4/s7hIKwcPyt3bhSzR7nrzhAIGgAK1jSIEAINQhuKZIDDT+XkEwYyJfUMEyHnf3/WAaiC4fis8UeBRI3EGtg1FhHxe3cVdhXy+aSFyhQJhakru37ihADAgjBqBxQ8Wo5YVIJ+HuoqCyufbL2oQJKODrhUgpghBwAUgirc1KPm96clS6chbw3A9pVEFKDY3th48Fy6UCgJwgDAhqxO6VEAgtvLM8Xc+PUTpjBYxTSzkmSpF2pU3H97Jfh6t/olSaZSrtpa0Nsuxmkgv2WLx4mcnJk1Jq4rLrZmrDGRK+s5MsNA01o4VIIJjK2Xosf1nRzPjn6yzbcNpE0ACSWmX/iu+8ODVH749ev2bj+7D9wlh2OTa/akpHRYK9rcvT/gnDo1cN2VjACcZOwmJo4mu345eB3B5bs53crnQdqVATaBAaVeDvNb9RaBcD8xGjz8/GQFgXLiQ+Gxu9iVLuYLdn9HV4bTjGWbXUclwQwRQLsFzKaFc1ywkYiHWSMvClsUaIWauLN9XAAgffFCrN5UvfrqpAJBlIRgRZtiqEYkXy8JcFUlrTpyRHmiUACJqWYB6TaRTwwJAMDtbqzeVFw+ONp4BAoGkpUQAUIpotSzDwEbk3KMCewoSEYylnTWg+c5wMBQgCIhwr2hH4k2DoYCAIIJs3QKb0bUjE4Gl9jlb7VKMdnbL1hY1C1BxjdPxpq5pVA+POMpp010EykuhWl47YCqp3vOBugVSGuV4UzcKsHJTqnzv3+8h9lcCKSIS5k3GIBHleGQqxZW17M1S7d1WFwCd835SRCVDI0AzC+1YAREIuS6ksnb28uk3OqaUfQHVnRlqaeJmFurBE3vZ6fl5jb+h8VybvX4JWIhla63RIXGrb6Ehz6nEm3o4xGQXZmbMdH4eC6e2M8keUD/E5cim4k0DRaOtDvFgKAAIEaFYVWlggEOJTAqrwCCGEqiFEisVjALbo1EBkaDF1WL9J9xuXHZK/bI4IZuoZoLskCSCuXYK1Po0nkTWa2Gu9enjT0Bmh0BELNCOSjpuERCUwmoJQ4mJxl8cz59PKzcz5UCUsGvJVh0LYgeirEss1pJ2UsTVyu9XgpPLdRldWaSxLPNnpseHx81hxyg2nLi5AAC4Grh2K7p2Mriy3OjXzZiPHVpq6/tzHYOTMMwx+rQKAlA453cklFwu7NuYT9Av/A+7LYHoRkxLmAAAAABJRU5ErkJggg==";
  const BASALT = "data:image/png;base64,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";
  const CSS = `
    pi-web-app { top: ${H}px !important; height: calc(100dvh - ${H}px) !important; }
    #piw-bar {
      position: fixed; top: 0; left: 0; right: 0; height: ${H}px;
      z-index: 2147483647; display: flex; align-items: center;
      padding: 0 0 0 12px; background: var(--pi-bg, #f7f1e6);
      color: var(--pi-text, #15131b);
      font: 12.5px/1 var(--pi-font, system-ui, sans-serif);
      user-select: none; -webkit-user-select: none;
      -webkit-app-region: drag;
    }
    #piw-bar .piw-logo { width: 18px; height: 18px; flex: none; display: block; }
    #piw-bar .piw-spacer { flex: 1; }
    /* The two tabs: the pi logo shows the pi-web page, the pulse shows the
       embedded basalt stats page. The active tab keeps full color, the
       inactive one dims. */
    #piw-tabs {
      display: flex; align-items: center; gap: 3px; flex: none;
      -webkit-app-region: no-drag;
    }
    #piw-tabs .piw-tab {
      width: 26px; height: 26px; padding: 0; border: none; border-radius: 8px;
      background: transparent; cursor: pointer; display: flex;
      align-items: center; justify-content: center; flex: none;
      -webkit-app-region: no-drag;
    }
    #piw-tabs .piw-tab:hover { background: color-mix(in srgb, var(--pi-text, #15131b) 8%, transparent); }
    #piw-tabs .piw-tab svg {
      width: 15px; height: 15px; flex: none;
      stroke: var(--pi-muted, #626262); stroke-width: 2; fill: none;
      stroke-linecap: round; stroke-linejoin: round;
    }
    #piw-tabs .piw-tab:not(.piw-on) { opacity: .45; }
    #piw-tabs .piw-tab.piw-on svg { stroke: var(--pi-text, #15131b); }
    /* Monitoring tab: the basalt stats page lives in this iframe below the
       bar. It sits under the bar's z-index and above the page. While the
       engine is down the iframe hides and the placeholder shows. */
    #piw-stats {
      position: fixed; top: ${H}px; left: 0; right: 0; bottom: 0;
      z-index: 2147483000; background: var(--pi-bg, #f7f1e6); display: none;
    }
    #piw-stats.show { display: block; animation: piw-in 160ms cubic-bezier(.2, 0, 0, 1); }
    #piw-stats.piw-hide { animation: piw-out 140ms ease forwards; }
    @keyframes piw-in { from { opacity: 0; transform: translateY(10px); } to { opacity: 1; transform: none; } }
    @keyframes piw-out { from { opacity: 1; transform: none; } to { opacity: 0; transform: translateY(10px); } }
    #piw-stats iframe { width: 100%; height: 100%; border: 0; display: none; }
    #piw-stats.piw-stats-live iframe { display: block; }
    #piw-stats .piw-stats-off {
      position: absolute; inset: 0; display: none;
      align-items: center; justify-content: center;
      font: 500 13px/1.5 var(--pi-font, system-ui, sans-serif);
      color: var(--pi-muted, color-mix(in srgb, var(--pi-text, #15131b) 60%, transparent));
    }
    #piw-stats:not(.piw-stats-live) .piw-stats-off { display: flex; }
    #piw-ctlwrap {
      position: absolute; left: 50%; top: 50%;
      transform: translate(-50%, -50%);
      -webkit-app-region: no-drag;
    }
    #piw-ctl {
      display: flex; align-items: center; height: 24px; padding: 0 9px;
      border: none; border-radius: 10px; cursor: pointer;
      background: transparent;
      color: inherit; font: inherit; white-space: nowrap;
      -webkit-app-region: no-drag;
    }
    #piw-ctl:hover { background: color-mix(in srgb, var(--pi-text, #15131b) 8%, transparent); }
    #piw-ctl.piw-muted { opacity: .7; }
    #piw-label .piw-name {
      font-weight: 500;
      color: color-mix(in srgb, var(--pi-text, #15131b) 82%, transparent);
    }
    #piw-label .piw-speed {
      color: color-mix(in srgb, var(--pi-text, #15131b) 60%, transparent);
    }
    #piw-menu {
      -webkit-app-region: no-drag;
      display: none; position: absolute; top: 3px;
      left: 0; right: 0; margin-left: auto; margin-right: auto;
      width: min(260px, calc(100vw - 24px)); box-sizing: border-box;
      padding: 0 0 6px;
      background: var(--pi-bg, #f7f1e6); color: var(--pi-text, #15131b);
      border: 1px solid var(--pi-border-muted, color-mix(in srgb, var(--pi-text, #15131b) 14%, transparent));
      border-radius: 14px; overflow: hidden;
      box-shadow: 0 12px 40px var(--pi-shadow, rgba(0, 0, 0, .18)),
                  0 2px 8px var(--pi-shadow, rgba(0, 0, 0, .10));
      z-index: 2;
    }
    #piw-menu.show { display: block; }
    /* Morph: the panel grows out of the pill; content reveals with it. */
    #piw-mhdr, .piw-sect, #piw-menu button, #piw-upd {
      transition: opacity 110ms ease, transform 110ms ease;
    }
    #piw-menu.piw-enter #piw-mhdr,
    #piw-menu.piw-enter .piw-sect,
    #piw-menu.piw-enter button,
    #piw-menu.piw-enter #piw-upd {
      opacity: 0; transform: translateY(6px);
    }
    #piw-menu.piw-closing #piw-mhdr,
    #piw-menu.piw-closing .piw-sect,
    #piw-menu.piw-closing button,
    #piw-menu.piw-closing #piw-upd {
      opacity: 0; transition: opacity 80ms ease;
    }
    /* Header row sits at title-bar level; the separator lands exactly
       where the window header ends. Text size matches the pill label. */
    #piw-mhdr {
      height: calc(${H}px - 4px); display: flex; align-items: center; justify-content: center;
      padding: 0 14px;
      background: var(--pi-selection-bg, #eaeaea);
      font-weight: 500;
      color: color-mix(in srgb, var(--pi-text, #15131b) 82%, transparent);
      white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
      border-bottom: 1px solid var(--pi-border-muted, color-mix(in srgb, var(--pi-text, #15131b) 14%, transparent));
    }
    .piw-sect {
      padding: 7px 10px 5px;
      font: 600 11px/1 var(--pi-font, system-ui, sans-serif);
      letter-spacing: .04em;
      color: var(--pi-muted, color-mix(in srgb, var(--pi-text, #15131b) 60%, transparent));
    }
    #piw-menu button {
      display: flex; align-items: center; gap: 11px;
      width: 100%; text-align: left;
      font: 400 13px/1.3 var(--pi-font, system-ui, sans-serif);
      color: var(--pi-text, #15131b); background: transparent; border: none;
      border-radius: 0;
      padding: 8px 10px; cursor: pointer; white-space: nowrap;
    }
    #piw-menu button:hover { background: var(--pi-surface-hover, color-mix(in srgb, var(--pi-text, #15131b) 10%, transparent)); }
    #piw-menu button svg {
      width: 16px; height: 16px; flex: none;
      stroke: var(--pi-muted, #626262); stroke-width: 2; fill: none;
      stroke-linecap: round; stroke-linejoin: round;
    }
    #piw-menu button:hover svg { stroke: var(--pi-text, #15131b); }
    #piw-upd {
      display: none; padding: 7px 10px 5px; margin: 4px 6px 0;
      white-space: nowrap;
      font: 400 12px/1.4 var(--pi-font, system-ui, sans-serif);
      color: var(--pi-muted, color-mix(in srgb, var(--pi-text, #15131b) 60%, transparent));
    }
    /* Section header for the picker: an icon beside the label, matching
       the button iconography. */
    #piw-mh { display: flex; align-items: center; gap: 7px; }
    #piw-mh svg {
      width: 13px; height: 13px; flex: none;
      stroke: currentColor; stroke-width: 2; fill: none;
      stroke-linecap: round; stroke-linejoin: round;
    }
    /* Divider between the menu body and the Check-updates row: a separate
       line with breathing room, so a highlighted item never merges with it.
       The update area is reachable in both menu states. */
    #piw-menu .piw-msep {
      height: 1px; margin: 8px 10px 4px;
      background: color-mix(in srgb, var(--pi-text, #15131b) 8%, transparent);
    }
    #piw-mlist button .piw-mtitle { flex: 1; overflow: hidden; text-overflow: ellipsis; }
    #piw-mlist button .piw-mcheck { color: var(--pi-accent, #0969da); }
    #piw-mlist button.piw-off { opacity: .55; }
    #piw-upd.piw-upd-click {
      cursor: pointer;
      color: var(--pi-accent, #0969da);
    }
    #piw-upd.piw-upd-click:hover { text-decoration: underline; }
    .piw-wbtn {
      -webkit-app-region: no-drag;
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
    '<div id="piw-tabs">' +
    '<button class="piw-tab piw-on" id="piw-tab-chat"><img class="piw-logo" alt="" src="' + LOGO + '"></button>' +
    '<button class="piw-tab" id="piw-tab-stats"><img class="piw-logo" alt="" src="' + BASALT + '"></button>' +
    '</div>' +
    '<div id="piw-ctlwrap">' +
    '<button id="piw-ctl">' +
      '<span id="piw-label">Basalt…</span>' +
    '</button>' +
    '</div>' +
    '<div id="piw-menu">' +
      '<div id="piw-mhdr"></div>' +
      '<div class="piw-sect" id="piw-eng">Engine</div>' +
      '<button data-act="stop"><svg viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="2"/></svg>Stop</button>' +
      '<button data-act="restart"><svg viewBox="0 0 24 24"><polyline points="23 4 23 10 17 10"/><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10"/></svg>Restart</button>' +
      '<div class="piw-sect" id="piw-mh" style="display:none">Available Models</div>' +
      '<div id="piw-mlist"></div>' +
      '<div class="piw-msep"></div>' +
      '<button data-act="check"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>Check updates</button>' +
      '<div id="piw-upd"></div>' +
    '</div>' +
    '<span class="piw-spacer"></span>' +
    '<button class="piw-wbtn" id="piw-min"><svg viewBox="0 0 10 10"><path d="M0 5h10"/></svg></button>' +
    '<button class="piw-wbtn" id="piw-max"><svg viewBox="0 0 10 10"><rect x=".5" y=".5" width="9" height="9"/></svg></button>' +
    '<button class="piw-wbtn piw-close" id="piw-close"><svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10"/></svg></button>';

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
      else if (m === "restart") await fetch(HOST + "/restart");
      else if (m === "check") await fetch(HOST + "/check");
      else if (m === "update") await fetch(HOST + "/update");
      else if (m === "dragstart") await win("start_dragging");
      else if (m.startsWith("switch:")) {
        await fetch(HOST + "/switch?pack=" + encodeURIComponent(m.slice(7)));
      }
      else if (m.startsWith("select:")) {
        await fetch(HOST + "/select?cfg=" + encodeURIComponent(m.slice(7)));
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
    const mhdrEl = $("piw-mhdr");
    const logo = bar.querySelector(".piw-logo");
    let prevName = null;
    let prevSpeed = null;
    let prevMuted = null;
    let prevOk = null;
    let prevUpd = null;
    let updShown = false;
    let prevUpdShown = null;
    let prevUpdClick = null;
    let updText = null;
    let updResult = null;
    const engEl = $("piw-eng");
    let prevEng = null;

    function render() {
      if (!state) return;
      const ctl = $("piw-ctl");
      let name = "Basalt";
      let speed = "stopped";
      let muted = false;
      if (state.running && !state.loading && state.loaded) {
        name = state.model || "?";
        speed = state.speed
          ? fmtSpeed(state.speed) + " tok/s" + (state.generating ? "" : " · idle")
          : "idle";
      } else if (state.loading) {
        speed = "loading model…";
      } else if (state.running && !state.loaded) {
        speed = "not loaded";
        muted = true;
      } else {
        muted = true;
      }
      const upd = updText !== null ? updText : (state.update_status || "");
      if (upd && updActive(upd)) {
        speed = upd;
        muted = false;
      }
      if (state.launch_error) {
        speed = state.launch_error;
        muted = true;
      }
      const tp = themePayload();
      renderStats(tp);
      if (name !== prevName) { nameEl.textContent = name; prevName = name; }
      const speedText = " · " + speed;
      if (speedText !== prevSpeed) { speedEl.textContent = speedText; prevSpeed = speedText; }
      mhdrEl.textContent = name + speedText;
      const eng = "Basalt" + (state.version ? " v" + state.version : "");
      if (eng !== prevEng) { engEl.textContent = eng; prevEng = eng; }
      if (upd !== prevUpd || updShown !== prevUpdShown) {
        updEl.textContent = upd;
        updEl.style.display = updShown && upd ? "block" : "none";
        const clickable = upd.startsWith("Update available");
        if (clickable !== prevUpdClick) {
          updEl.classList.toggle("piw-upd-click", clickable);
          prevUpdClick = clickable;
        }
        prevUpd = upd;
        prevUpdShown = updShown;
      }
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

    // Click on the model zone opens the engine menu. The panel morphs out
    // of the pill: its box grows from the pill's rect to the panel's rect.
    const menu = $("piw-menu");
    const ctl = $("piw-ctl");
    const REDUCED =
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const EASE_OUT = "cubic-bezier(.2, 0, 0, 1)";
    const EASE_IN = "cubic-bezier(.3, 0, .8, .4)";

    function pillRectInBar() {
      const B = $("piw-bar").getBoundingClientRect();
      const P = ctl.getBoundingClientRect();
      return {
        B,
        pill: { top: P.top - B.top, left: P.left - B.left, width: P.width, height: P.height },
      };
    }
    function setMenuBox(r, transition) {
      menu.style.transition = transition;
      menu.style.top = r.top + "px";
      menu.style.left = r.left + "px";
      menu.style.right = "auto";
      menu.style.marginLeft = "0";
      menu.style.marginRight = "0";
      menu.style.width = r.width + "px";
      menu.style.height = r.height + "px";
    }
    function clearMenuBox() {
      menu.style.transition = "";
      menu.style.top = "";
      menu.style.left = "";
      menu.style.right = "";
      menu.style.marginLeft = "";
      menu.style.marginRight = "";
      menu.style.width = "";
      menu.style.height = "";
      menu.style.overflow = "";
      menu.style.backgroundColor = "";
    }
    function openMenu() {
      // The check-result segment stays hidden until the user asks for it.
      updShown = false;
      updEl.style.display = "none";
      // Stopped engine: the panel is the model picker, not the engine menu.
      const stopped = state && !state.running && !state.loading;
      setMenuMode(stopped);
      if (stopped) loadModels();
      ctl.classList.add("piw-open");
      if (REDUCED) {
        menu.classList.add("show");
        return;
      }
      const { B, pill } = pillRectInBar();
      menu.classList.add("show", "piw-enter");
      menu.style.overflow = "hidden";
      menu.style.height = "auto";
      const F = menu.getBoundingClientRect();
      const fin = { top: F.top - B.top, left: F.left - B.left, width: F.width, height: F.height };
      setMenuBox(pill, "none");
      menu.style.backgroundColor = getComputedStyle(ctl).backgroundColor;
      void menu.offsetWidth;
      menu.classList.remove("piw-enter");
      const t = "top 150ms " + EASE_OUT + ", left 150ms " + EASE_OUT +
        ", width 150ms " + EASE_OUT + ", height 150ms " + EASE_OUT +
        ", background-color 150ms " + EASE_OUT;
      setMenuBox(fin, t);
      menu.style.backgroundColor = "var(--pi-bg, #f7f1e6)";
      clearTimeout(menu._morphT);
      menu._morphT = setTimeout(clearMenuBox, 170);
    }
    function closeMenu() {
      ctl.classList.remove("piw-open");
      if (!menu.classList.contains("show") || menu.classList.contains("piw-closing")) return;
      if (REDUCED) {
        menu.classList.remove("show");
        return;
      }
      clearTimeout(menu._morphT);
      const { B, pill } = pillRectInBar();
      const F = menu.getBoundingClientRect();
      const fin = { top: F.top - B.top, left: F.left - B.left, width: F.width, height: F.height };
      const pillBg = getComputedStyle(ctl).backgroundColor;
      setMenuBox(fin, "none");
      void menu.offsetWidth;
      menu.classList.add("piw-closing");
      const t = "top 100ms " + EASE_IN + ", left 100ms " + EASE_IN +
        ", width 100ms " + EASE_IN + ", height 100ms " + EASE_IN +
        ", background-color 100ms " + EASE_IN;
      setMenuBox(pill, t);
      menu.style.backgroundColor = pillBg;
      menu._morphT = setTimeout(() => {
        menu.classList.remove("show", "piw-closing");
        clearMenuBox();
      }, 120);
    }

    // Menu shape follows the engine state: running shows the engine menu,
    // stopped shows the model picker; Check updates stays reachable below
    // the divider in both.
    const mhEl = $("piw-mh");
    const mlistEl = $("piw-mlist");
    const engBtns = () =>
      Array.from(document.querySelectorAll('#piw-menu button[data-act="stop"], #piw-menu button[data-act="restart"]'));
    function setMenuMode(stopped) {
      engEl.style.display = stopped ? "none" : "";
      for (const b of engBtns()) b.style.display = stopped ? "none" : "";
      mhEl.style.display = stopped ? "" : "none";
      mlistEl.style.display = stopped ? "" : "none";
    }
    // The models folder is read here only — on menu open with the engine
    // stopped. No background scanning.
    // The picker rows carry a package icon on the left, like every other
    // menu item.
    const MODEL_ICON =
      '<svg viewBox="0 0 24 24"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><polyline points="3.27 6.94 12 12.01 20.73 6.94"/><line x1="12" y1="22.08" x2="12" y2="12"/></svg>';
    function loadModels() {
      mlistEl.textContent = "";
      fetch(HOST + "/models")
        .then((r) => r.json())
        .then((items) => {
          if (!state || state.running || state.loading) return;
          for (const it of items) {
            const b = document.createElement("button");
            b.dataset.cfg = it.cfg;
            b.innerHTML = MODEL_ICON;
            const t = document.createElement("span");
            t.className = "piw-mtitle";
            t.textContent = it.title;
            b.appendChild(t);
            if (it.current) {
              const c = document.createElement("span");
              c.className = "piw-mcheck";
              c.textContent = "\u2713";
              b.appendChild(c);
            }
            mlistEl.appendChild(b);
          }
          if (!items.length) {
            const e = document.createElement("button");
            e.className = "piw-off";
            e.disabled = true;
            e.textContent = "No serve configs found";
            mlistEl.appendChild(e);
          }
        })
        .catch(() => {});
    }

    // The background engine update writes its progress into
    // state.update_status: the label shows it while the work runs, the menu
    // row keeps the last line until the next Update click.
    const updEl = $("piw-upd");
    const UPD_ACTIVE = ["Checking", "Downloading", "Extracting", "Installing", "Restarting"];
    const updActive = (s) => UPD_ACTIVE.some((p) => s.startsWith(p));
    // Clicking the "Update available" segment starts the download+install.
    updEl.addEventListener("click", () => {
      if (updResult && updResult.startsWith("Update available")) {
        updText = null;
        updResult = null;
        host("update");
      }
    });
    // Hover-driven menu: hovering the pill opens it, and moving the cursor
    // off both the pill and the panel closes it. The small grace period lets
    // the pointer travel between the two and the open morph finish before a
    // close is committed.
    let hoverPill = false;
    let hoverMenu = false;
    let hoverCloseT = null;
    const hoverMaybeClose = () => {
      clearTimeout(hoverCloseT);
      hoverCloseT = setTimeout(() => {
        if (!hoverPill && !hoverMenu && menu.classList.contains("show")) {
          closeMenu();
        }
      }, 100);
    };
    ctl.addEventListener("mouseenter", () => {
      hoverPill = true;
      clearTimeout(hoverCloseT);
      if (!menu.classList.contains("show")) openMenu();
    });
    ctl.addEventListener("mouseleave", () => {
      hoverPill = false;
      hoverMaybeClose();
    });
    menu.addEventListener("mouseenter", () => {
      hoverMenu = true;
      clearTimeout(hoverCloseT);
    });
    menu.addEventListener("mouseleave", () => {
      hoverMenu = false;
      hoverMaybeClose();
    });

    $("piw-ctl").onclick = (e) => {
      e.stopPropagation();
      // Inactive engine: the click opens the model picker; the pick itself
      // launches the engine on the chosen serve config.
      const active = state && (state.running || state.loading);
      if (!active) {
        if (!menu.classList.contains("show")) openMenu();
        else closeMenu();
        return;
      }
      // Active engine: hover opens the menu; a click only makes sure it is
      // open (for touch/tap). Moving the cursor away is what closes it.
      if (!menu.classList.contains("show")) openMenu();
    };
    menu.addEventListener("click", (e) => {
      const btn = e.target.closest && e.target.closest("button");
      if (!btn) return;
      const act = btn.dataset.act;
      if (!act && !btn.dataset.cfg) return;
      if (act === "check") {
        // Event-driven: show "Checking…" now, then apply the server's answer
        // straight from the fetch — the outcome never waits on a poll.
        updShown = true;
        updText = "Checking…";
        render();
        fetch(HOST + "/check")
          .then((r) => r.text())
          .then((text) => {
            updText = text;
            updResult = text;
            render();
          })
          .catch(() => {
            updText = "Check failed";
            updResult = null;
            render();
          });
        return;
      }
      closeMenu();
      if (btn.dataset.cfg) host("select:" + btn.dataset.cfg);
      else if (act === "restart") host("restart");
      else if (act === "stop") host("stop");
    });
    document.addEventListener("click", (e) => {
      if (!menu.contains(e.target) && e.target.id !== "piw-ctl") closeMenu();
    });
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") closeMenu();
    });
    // The two tabs. The stats tab holds the basalt stats page in an iframe
    // inside this window; the frame is created on the first visit and kept
    // alive across switches. It (re)loads whenever the engine comes up or
    // the pi-web theme changes, and carries the palette to the frame.
    const tabChat = $("piw-tab-chat");
    const tabStats = $("piw-tab-stats");
    const stats = document.createElement("div");
    stats.id = "piw-stats";
    stats.innerHTML =
      '<div class="piw-stats-off">Engine stopped — start it from the model pill</div>';
    document.body.appendChild(stats);
    let statsOpen = false;
    let statsFrame = null;
    let statsLive = false;
    let statsKey = null;

    // Palette for the stats frame. The raw --pi-* tokens may be color-mix()
    // chains valid only in this document, so colors are resolved through a
    // probe element to concrete rgb() values; fonts are plain stacks and go
    // through as written.
    const probe = document.createElement("span");
    probe.style.cssText = "display:none";
    function resolve(v, fallback) {
      try {
        probe.style.color = "var(" + v + ", " + fallback + ")";
        document.body.appendChild(probe);
        return getComputedStyle(probe).color || fallback;
      } catch (e) {
        return fallback;
      } finally {
        probe.remove();
      }
    }
    const rawVar = (v) => getComputedStyle(document.documentElement).getPropertyValue(v).trim();
    const relLum = (c) => {
      let p = null;
      const m = /rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/.exec(c || "");
      if (m) p = [+m[1], +m[2], +m[3]];
      else if ((c || "")[0] === "#" && c.length >= 7) p = [0, 2, 4].map((i) => parseInt(c.substr(1 + i, 2), 16));
      if (!p) return null;
      const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); };
      return 0.2126 * f(p[0]) + 0.7152 * f(p[1]) + 0.0722 * f(p[2]);
    };
    function themePayload() {
      const bg = resolve("--pi-bg", "#f7f1e6");
      const lum = relLum(bg);
      return {
        bg: bg,
        surf: resolve("--pi-surface", "#fffdf8"),
        hov: resolve("--pi-surface-hover", "#eae4d8"),
        sel: resolve("--pi-selection-bg", "#eaeaea"),
        line: resolve("--pi-border", "#d8d2c6"),
        lineS: resolve("--pi-border-muted", "#e3ded3"),
        fg: resolve("--pi-text", "#15131b"),
        fg2: resolve("--pi-text-secondary", "#55514a"),
        fg3: resolve("--pi-dim", "#8a857c"),
        acc: resolve("--pi-accent", "#0969da"),
        accB: resolve("--pi-accent-border", "#0969da"),
        sc: lum == null ? "dark" : lum > 0.4 ? "light" : "dark",
        font: rawVar("--pi-font"),
        mono: rawVar("--pi-mono"),
      };
    }

    // Caching: the frame survives tab switches untouched. It remounts only
    // on real changes (engine went up/down, theme changed); a change that
    // happens while the tab is hidden is remembered and applied lazily on
    // the next open, so switching tabs never reloads the page.
    function renderStats(tp) {
      // Called from render() with the payload, and from setStats() on tab
      // open with nothing — compute it here so the frame never mounts with
      // a missing theme (that used to load the page unthemed for a second).
      tp = tp || themePayload();
      const live = !!(state && state.running && state.stats_url);
      const key = JSON.stringify(tp);
      stats.classList.toggle("piw-stats-live", live);
      if (!live) {
        // The frame is dead with the engine; forget it so its return
        // remounts fresh instead of showing the dead page.
        statsLive = false;
        statsKey = null;
        return;
      }
      const changed = live !== statsLive || key !== statsKey;
      if (!statsOpen) {
        if (changed) { statsLive = true; statsKey = null; }
        return;
      }
      if (changed) mountStats(key);
    }
    function mountStats(key) {
      if (statsFrame) statsFrame.remove();
      statsFrame = document.createElement("iframe");
      statsFrame.setAttribute("title", "Basalt stats");
      stats.insertBefore(statsFrame, stats.firstChild);
      statsFrame.src = state.stats_url + "#piw-theme=" + encodeURIComponent(key);
      statsKey = key;
      statsLive = true;
    }
    function setStats(open) {
      if (open === statsOpen) return;
      statsOpen = open;
      tabChat.classList.toggle("piw-on", !open);
      tabStats.classList.toggle("piw-on", open);
      if (open) {
        stats.classList.remove("piw-hide");
        stats.classList.add("show");
        renderStats();
      } else if (REDUCED) {
        stats.classList.remove("show", "piw-hide");
      } else {
        // The fade-out runs; animationend drops the overlay once it lands.
        stats.classList.add("piw-hide");
      }
    }
    stats.addEventListener("animationend", (e) => {
      if (e.animationName === "piw-out" && !statsOpen) {
        stats.classList.remove("show", "piw-hide");
      }
    });
    tabChat.onclick = (e) => { e.stopPropagation(); setStats(false); };
    tabStats.onclick = (e) => { e.stopPropagation(); setStats(true); };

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
    const dragCleanup = () => {
      dragPending = null;
      window.removeEventListener("mousemove", dragMove, true);
      window.removeEventListener("mouseup", dragEnd, true);
    };
    const dragMove = (e) => {
      if (!dragPending) return;
      // Stale press: the left button is no longer down (the mouseup was
      // missed — pointer released outside the window, alt-tab, a notification
      // stealing focus). Drop the pending press instead of firing a phantom
      // drag, which can wedge the system move loop and leave the window
      // undraggable.
      if (!(e.buttons & 1)) { dragCleanup(); return; }
      const dx = e.clientX - dragPending.x;
      const dy = e.clientY - dragPending.y;
      if (dx * dx + dy * dy > 25) {
        dragCleanup();
        host("dragstart");
      }
    };
    const dragEnd = () => dragCleanup();
    bar.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      if (e.target.closest("#piw-ctl, .piw-wbtn, .piw-tab, #piw-confirm")) return;
      e.preventDefault();
      dragPending = { x: e.clientX, y: e.clientY };
      window.addEventListener("mousemove", dragMove, true);
      window.addEventListener("mouseup", dragEnd, true);
    });
    // A press abandoned by focus loss must not linger and turn into a drag
    // on the next hover over the bar.
    window.addEventListener("blur", () => { if (dragPending) dragCleanup(); });

    // Passive freeze recorder: logs main-thread stalls (heartbeat gap, long
    // task) and frame-presentation gaps (rAF) to the host. Rare random
    // freezes then show up in wrapper-freeze.log on their own — no need to
    // catch them by hand. hb-gap/longtask => main thread was blocked;
    // raf-gap without those => the compositor/GPU stalled while JS was fine.
    (function freezeWatch() {
      const send = (kind, dur, extra) => {
        try {
          fetch(
            HOST + "/flog?kind=" + encodeURIComponent(kind) +
              "&dur=" + Math.round(dur) +
              "&extra=" + encodeURIComponent(extra || ""),
            { keepalive: true },
          ).catch(() => {});
        } catch (e) { /* host not up yet */ }
      };
      let last = performance.now();
      setInterval(() => {
        const now = performance.now();
        const gap = now - last;
        last = now;
        if (gap > 400) send("hb-gap", gap, "");
      }, 100);
      try {
        new PerformanceObserver((list) => {
          for (const e of list.getEntries()) {
            if (e.duration > 400) {
              const a = e.attribution || {};
              send("longtask", e.duration, (a.containerType || "?") + ":" + (a.name || "?"));
            }
          }
        }).observe({ entryTypes: ["longtask"] });
      } catch (e) { /* Long Task API not supported */ }
      let prevFrame = 0;
      const tick = (t) => {
        if (prevFrame && t - prevFrame > 300) send("raf-gap", t - prevFrame, "");
        prevFrame = t;
        requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
    })();

    // Double click on empty bar space toggles maximize/restore, like the
    // native caption does.
    bar.addEventListener("dblclick", (e) => {
      if (e.target.closest("#piw-ctl, .piw-wbtn, .piw-tab, #piw-confirm")) return;
      host("max");
    });

    // Composer overlay: a wrapper-owned widget anchored beside the pi-web
    // status bar: model-context tokens (ctx) and engine restart cycles (↻).
    // pi-web's DOM is never mutated in place: the widget is a sibling node
    // inserted next to the lit-rendered div.bar, and a MutationObserver
    // re-anchors it whenever lit re-renders the row. Context tokens are
    // read (not written) from the bar's rendered "{percent}/{size}" text;
    // the restart count arrives from the host via /state.

    let cwBar = null, cwHost = null;
    const cw = document.createElement("span");
    cw.className = "piw-cw";
    cw.style.cssText = "margin-right:10px;font-variant-numeric:tabular-nums;white-space:pre";
    // The whole pi-web UI lives inside the <pi-web-app> shadow root (and
    // nested shadow roots below it), so the status bar must be found by
    // walking across shadow boundaries. The DOM is windowed (only visible
    // messages render), which keeps the walk cheap at the 1 s poll cadence.
    function findStatusBar() {
      const walk = (root, depth) => {
        if (depth > 24) return null;
        for (const el of root.querySelectorAll("*")) {
          if (el.shadowRoot) {
            const r = walk(el.shadowRoot, depth + 1);
            if (r) return r;
          }
          const cls = (el.className && String(el.className)) || "";
          if (el.tagName === "DIV" && cls.split(/\s+/).includes("bar")) {
            const t = el.textContent || "";
            if (/\u2191/.test(t) && /\u2193/.test(t)) return el;
          }
        }
        return null;
      };
      return walk(document, 0);
    }

    function composerWidgets() {
      const sb = findStatusBar();
      const anchored = sb && cw.parentNode === sb.parentNode && sb.previousElementSibling === cw;
      if (!anchored) {
        if (cw.parentNode) cw.parentNode.removeChild(cw);
        cwBar = sb;
        cwHost = sb ? sb.parentNode : null;
        if (cwHost) {
          cwHost.insertBefore(cw, sb);
          cw.style.color = getComputedStyle(sb).color;
          if (!cwHost.__piwCwObs) {
            cwHost.__piwCwObs = new MutationObserver(() => composerWidgets());
            cwHost.__piwCwObs.observe(cwHost, { childList: true });
          }
        }
      }
      if (!sb) return;
      const m = /(\d+(?:[.,]\d+)?)\s*%\s*\/\s*(\d+(?:[.,]\d+)?)([KMkm])?/.exec(sb.textContent);
      let ctx = "ctx \u2013";
      if (m) {
        const pct = parseFloat(m[1].replace(",", "."));
        let size = parseFloat(m[2].replace(",", "."));
        const u = (m[3] || "").toUpperCase();
        if (u === "K") size *= 1e3;
        else if (u === "M") size *= 1e6;
        if (size > 0 && isFinite(pct)) {
          const tok = Math.round((pct / 100) * size);
          ctx = "ctx " + (tok >= 1e6 ? (tok / 1e6).toFixed(1) + "M" : tok >= 1e4 ? Math.round(tok / 1e3) + "K" : (tok / 1e3).toFixed(1) + "K");
        }
      }
      const launches = (state && state.engine_launches) || 0;
      cw.textContent = ctx + "  \u21BB" + Math.max(0, launches - 1);
      cw.title = "Tokens in the model's current context; \u21BB = engine restart cycles since the wrapper started (" + launches + " launches)";
    }

    let polling = false;
    async function poll() {
      if (polling || document.hidden) return;
      polling = true;
      try {
        const r = await fetch(HOST + "/state");
        state = await r.json();
        render();
        composerWidgets();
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
