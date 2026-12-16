import SignClient from '@walletconnect/sign-client';
import { renderSVG } from 'uqr';
import { connectOrien, orienAddress, signInWithOrien } from './orien-walletconnect.ts';
import '../../../../web/public/orien-sign-in.js';

const { newNonce, verifySignIn } = globalThis.OrienSignIn;
const byId = id => document.getElementById(id);
const status = byId('status'), account = byId('account'), qr = byId('qr');
const connect = byId('connect'), copy = byId('copy'), signin = byId('signin'), disconnect = byId('disconnect');
const projectId = import.meta.env.VITE_ORIEN_DEMO_PROJECT_ID;
let client, session;

function clearQR() {
  qr.hidden = copy.hidden = true;
  qr.removeAttribute('src');
  copy.onclick = null;
}
function reset() {
  clearQR();
  session = undefined;
  account.textContent = '';
  account.hidden = signin.hidden = disconnect.hidden = true;
  connect.hidden = false;
  status.textContent = 'Disconnected.';
}
async function start() {
  const sdk = await SignClient.init({ projectId, customStoragePrefix:'orien-connect-demo-v1', logger:'silent', telemetryEnabled:false,
    metadata:{ name:'Orien sign-in demo', url:location.origin, description:'Verify your Orien address', icons:[location.origin + '/icon-rounded-192.png'] } });
  for (const event of ['session_delete','session_expire']) {
    sdk.on(event, ({topic}) => { if (topic === session?.topic) reset(); });
  }
  return sdk;
}
connect.onclick = async () => {
  if (location.protocol !== 'https:' || !projectId) {
    status.textContent = 'Use an HTTPS demo site built with a WalletConnect app project ID.';
    return;
  }
  connect.disabled = true;
  status.textContent = 'Creating your connection…';
  try {
    client ??= await start();
    const {uri, approval} = await connectOrien(client);
    if (uri) {
      status.textContent = 'Scan in Orien Wallet or paste the private link into WalletConnect.';
      qr.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(renderSVG(uri, {border:4}));
      copy.onclick = async () => {
        try { await navigator.clipboard.writeText(uri); status.textContent = 'Link copied. Paste it only in your wallet.'; }
        catch { status.textContent = 'Copy unavailable. Scan the QR code instead.'; }
      };
      qr.hidden = copy.hidden = false;
      connect.hidden = true;
    }
    const approved = await approval();
    account.textContent = orienAddress(approved);
    session = approved;
    connect.hidden = true;
    account.hidden = signin.hidden = disconnect.hidden = false;
    status.textContent = 'Connected. Check this address before signing in.';
  } catch {
    reset();
    status.textContent = 'Connection declined or unavailable. Try a fresh code.';
  } finally {
    clearQR();
    connect.disabled = false;
  }
};
signin.onclick = async () => {
  const selected = session;
  const nonce = newNonce();
  signin.disabled = true;
  status.textContent = 'Review the sign-in request in Orien Wallet.';
  try {
    const {address,proof} = await signInWithOrien(client, selected, nonce);
    if (selected !== session) return;
    if (verifySignIn(proof, {origin:location.origin, nonce}) !== address) throw new Error();
    status.textContent = 'Signed in. Your Orien address was verified for this website.';
    signin.hidden = true;
  } catch {
    if (selected === session) status.textContent = 'Sign-in declined, expired or unverifiable.';
  } finally { signin.disabled = false; }
};
disconnect.onclick = async () => {
  disconnect.disabled = true;
  try { await client.disconnect({ topic:session.topic, reason:{code:6000,message:'User disconnected.'} }); reset(); }
  catch { status.textContent = 'Disconnect from Connected apps in Orien Wallet.'; }
  finally { disconnect.disabled = false; }
};
