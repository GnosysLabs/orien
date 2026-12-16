import SignClient from '@walletconnect/sign-client';
import { renderSVG } from 'uqr';
import { connectOrien, orienAddress, requestOrnPayment, signInWithOrien } from './orien-walletconnect.ts';
import '../../../../web/public/orien-sign-in.js';

const { newNonce, verifySignIn } = globalThis.OrienSignIn;
const byId = id => document.getElementById(id);
const status = byId('status'), account = byId('account'), qr = byId('qr');
const connect = byId('connect'), copy = byId('copy'), signin = byId('signin'), disconnect = byId('disconnect');
const projectId = import.meta.env.VITE_ORIEN_DEMO_PROJECT_ID;
const mixed = new URLSearchParams(location.search).get('mixed') === '1';
const evmChains = [1, 137, 42161, 10, 8453, 56, 43114];
const payment = byId('payment'), send = byId('send'), receipt = byId('receipt');
let client, session;
if (mixed) {
  document.title = document.querySelector('h1').textContent = 'ORIEN and EVM';
  status.textContent = 'Connect both addresses with Orien Wallet Connect Test. You can then sign in or request an ORN payment.';
  document.querySelector('footer').textContent = 'This demo links both addresses in your browser. EVM access is read-only. Approving a payment in your wallet sends real ORN.';
}

function clearQR() {
  qr.hidden = copy.hidden = true;
  qr.removeAttribute('src');
  copy.onclick = null;
}
function reset() {
  clearQR();
  session = undefined;
  payment.reset();
  signin.disabled = send.disabled = false;
  payment.hidden = receipt.hidden = true;
  receipt.textContent = account.textContent = '';
  account.hidden = signin.hidden = disconnect.hidden = true;
  connect.hidden = false;
  status.textContent = 'Disconnected.';
}
async function start() {
  const sdk = await SignClient.init({ projectId, customStoragePrefix:'orien-connect-demo-v1', logger:'silent', telemetryEnabled:false,
    metadata:{ name:mixed ? 'ORIEN and EVM demo' : 'Orien sign-in demo', url:location.origin, description:mixed ? 'Connect both accounts and request ORN payments' : 'Verify your Orien address', icons:[location.origin + '/icon-rounded-192.png'] } });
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
    const {uri, approval} = await connectOrien(client, mixed ? {evmChains, payments:true} : {});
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
    try {
      account.textContent = orienAddress(approved);
      if (mixed) {
        orienAddress(approved, 'orien_sendTransaction');
        const accounts = approved.namespaces.eip155?.accounts ?? [];
        const evm = accounts[0]?.split(':')[2];
        if (!/^0x[0-9a-fA-F]{40}$/.test(evm) || !evmChains.every(id => accounts.includes('eip155:' + id + ':' + evm)))
          throw new Error('Missing EVM networks.');
        account.textContent = 'ORIEN\n' + account.textContent + '\n\nEVM · 7 networks\n' + evm;
        payment.hidden = false;
      }
    } catch (error) {
      await client.disconnect({topic:approved.topic, reason:{code:6000,message:'Missing requested access.'}});
      throw error;
    }
    session = approved;
    connect.hidden = true;
    account.hidden = signin.hidden = disconnect.hidden = false;
    status.textContent = mixed ? 'Connected. Check both addresses.' : 'Connected. Check this address before signing in.';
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
  signin.disabled = send.disabled = true;
  status.textContent = 'Review the sign-in request in Orien Wallet.';
  try {
    const {address,proof} = await signInWithOrien(client, selected, nonce);
    if (selected !== session) return;
    if (verifySignIn(proof, {origin:location.origin, nonce}) !== address) throw new Error();
    status.textContent = 'Signed in. Your Orien address was verified for this website.';
    signin.hidden = true;
  } catch {
    if (selected === session) status.textContent = 'Sign-in declined, expired or unverifiable.';
  } finally { if (selected === session) signin.disabled = send.disabled = false; }
};
payment.onsubmit = async event => {
  event.preventDefault();
  if (!mixed || !session || send.disabled) return;
  const selected = session;
  const to = byId('to').value, amount = byId('amount').value;
  if (selected.expiry * 1000 <= Date.now()) { reset(); return; }
  if (to === orienAddress(selected) || amount === '0') {
    status.textContent = 'Enter another address and a positive amount.';
    return;
  }
  signin.disabled = send.disabled = true;
  receipt.hidden = true;
  status.textContent = 'Review the recipient, amount and fee in your wallet. You can decline to test without sending.';
  try {
    const reference = await requestOrnPayment(client, selected, to, amount);
    if (selected !== session) return;
    payment.reset();
    receipt.textContent = reference;
    receipt.hidden = false;
    status.textContent = 'Your wallet returned this payment reference.';
  } catch {
    if (selected === session) status.textContent = 'Payment declined or unconfirmed. Check Activity before making another request.';
  } finally { if (selected === session) signin.disabled = send.disabled = false; }
};
disconnect.onclick = async () => {
  disconnect.disabled = true;
  try { await client.disconnect({ topic:session.topic, reason:{code:6000,message:'User disconnected.'} }); reset(); }
  catch { status.textContent = 'Disconnect from Connected apps in Orien Wallet.'; }
  finally { disconnect.disabled = false; }
};
