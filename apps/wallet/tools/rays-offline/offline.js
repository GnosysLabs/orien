  // Only loaded in the isolated build. Use the same social routes and
  // rendering as the wallet. The account switch keeps the local database.
  async function offlineStart() {
    const local = (path,body=null) => invoke("market_call",{method:"LOCAL",path,body});
    const identity = await local("accounts");
    const picker = $("offline-account");
    for (const name of identity.names) picker.add(new Option(name,name,false,name===identity.current));
    const enter = async (action,value) => {
      picker.disabled = true;
      await local(action,value);
      if (action === "reset") {
        for (const name of identity.names) sessionStorage.removeItem("seen-"+name);
      } else {
        sessionStorage.setItem("seen-"+identity.current,JSON.stringify([...ry.seen]));
      }
      // Each fictional account starts with an empty inbox. Let the wallet
      // show its usual "while away" scene on return to that account.
      sessionStorage.setItem("rays-seen",sessionStorage.getItem("seen-"+value) || "[]");
      location.reload();
    };
    picker.onchange = () => enter("switch",picker.value);
    $("offline-reset").onclick = () => enter("reset",null);
    $("offline-feed").onclick = () => { leaveRoom(); cm.pinned=null; cmMode(false); openCommunity(); };
    $("offline-chat").onclick = () => openRoom("community");
    $("wm-home").onclick = $("offline-feed").onclick;
    board.me = await invoke("board_me");
    opening = false;
    await openCommunity();
    await ryLoad();
    const cards = document.querySelectorAll("#cm-feed article").length;
    const ready = !$("community").hidden && !$("rays-chip").hidden && ry.s?.eligible && cards > 0;
    await window.__TAURI__.core.invoke("offline_ready", {
      ready: !!ready, detail: JSON.stringify({cards, eligible: ry.s?.eligible, ready})
    });
  }
  offlineStart().catch(e=>{
    window.__TAURI__.core.invoke("offline_ready", {ready:false, detail:String(e)});
    covered(false);
    $("offline-error").hidden=false;
    $("offline-error").textContent="Offline session could not start. "+String(e);
  });
