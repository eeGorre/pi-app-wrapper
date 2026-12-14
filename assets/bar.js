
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
    const m = /piw-theme=([^&]+)/.exec(location.hash);
    if (!m) return;
    let t;
    try { t = JSON.parse(decodeURIComponent(m[1])); } catch (e) { return; }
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
  const BASALT_DARK = "data:image/png;base64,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";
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
    #piw-stats.show { display: block; }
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
      if (tp.sc !== prevBasaltSc) {
        if (!basaltImg) basaltImg = bar.querySelector("#piw-tab-stats .piw-logo");
        if (basaltImg) basaltImg.src = tp.sc === "dark" ? BASALT_DARK : BASALT;
        prevBasaltSc = tp.sc;
      }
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

    let prevBasaltSc = null;
    let basaltImg = null;
    function renderStats(tp) {
      if (!statsOpen) return;
      // Called from render() with the payload, and from setStats() on tab
      // open with nothing — compute it here so the frame never mounts with
      // a missing theme (that used to load the page unthemed for a second).
      tp = tp || themePayload();
      const live = !!(state && state.running && state.stats_url);
      stats.classList.toggle("piw-stats-live", live);
      if (live) {
        const key = JSON.stringify(tp);
        if (!statsLive || key !== statsKey) {
          if (statsFrame) statsFrame.remove();
          statsFrame = document.createElement("iframe");
          statsFrame.setAttribute("title", "Basalt stats");
          stats.insertBefore(statsFrame, stats.firstChild);
          statsFrame.src = state.stats_url + "#piw-theme=" + encodeURIComponent(key);
          statsKey = key;
        }
      }
      statsLive = live;
    }
    function setStats(open) {
      if (open === statsOpen) return;
      statsOpen = open;
      tabChat.classList.toggle("piw-on", !open);
      tabStats.classList.toggle("piw-on", open);
      stats.classList.toggle("show", open);
      if (open) renderStats();
    }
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
