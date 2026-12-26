import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { BaseError, formatUnits, isAddressEqual, type Address } from 'viem';
import { el1read } from 'df-elysium-core';
import { chain, LP_VAULT, MAX_AGE_MS } from './config';
import {
  answerTo, approveAgent, isApproved, load, orderOf, plan, sendAsk, sendHedge, type Outcome, type Sent, type State,
} from './hedge';
import { connect, type Wallet } from './wallet';

const AGENT_KEY = 'react-hedge.agent';
const short = (hex: string) => `${hex.slice(0, 6)}...${hex.slice(-4)}`;
const fixed = (value: bigint, decimals: number, digits: number) =>
  Number(formatUnits(value, decimals)).toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
const said = (error: unknown) =>
  error instanceof BaseError ? error.shortMessage : error instanceof Error ? error.message : String(error);
/** `2.5` percent as 250. `undefined` for anything that is not 0 to 100 with two decimals. */
const bps = (percent: string) => {
  if (!/^\d{1,3}(\.\d{1,2})?$/.test(percent)) return undefined;
  const [whole = '0', part = ''] = percent.split('.');
  const value = BigInt(whole) * 100n + BigInt(part.padEnd(2, '0'));
  return value <= 10_000n ? value : undefined;
};

type LastOrder = { sent: Sent; outcome?: Outcome; order?: string; waiting: boolean };

export function App() {
  const [state, setState] = useState<State>();
  const [wallet, setWallet] = useState<Wallet>();
  const [agent, setAgent] = useState<Address | undefined>(() => (localStorage.getItem(AGENT_KEY) as Address) ?? undefined);
  const [approved, setApproved] = useState(false);
  const [share, setShare] = useState('2');
  const [last, setLast] = useState<LastOrder>();
  const [busy, setBusy] = useState<string>();
  const [problem, setProblem] = useState<string>();
  /** Why the last reading failed, until one succeeds. */
  const [unread, setUnread] = useState<string>();

  const refresh = useCallback(async () => {
    const next = await load();
    setState(next);
    setUnread(undefined);
    if (agent) setApproved(await isApproved(agent, next.coreAccount));
  }, [agent]);

  useEffect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const tick = async () => {
      await refresh().catch((error) => !stopped && setUnread(said(error)));
      if (!stopped) timer = setTimeout(tick, 5_000);
    };
    void tick();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [refresh]);

  /** Runs one thing at a time and shows what went wrong. */
  const run = (label: string, work: () => Promise<void>) => async () => {
    setBusy(label);
    setProblem(undefined);
    await work().catch((error) => setProblem(said(error)));
    setBusy(undefined);
  };

  const onAsk = run('Asking', async () => {
    const outcome = await answerTo(await sendAsk(wallet!));
    if (!outcome) throw new Error('No answer in 30 seconds. Ask again.');
    localStorage.setItem(AGENT_KEY, outcome.signer);
    setAgent(outcome.signer);
  });

  const onApprove = run('Approving', async () => {
    await approveAgent(wallet!, agent!);
    await refresh();
  });

  const onHedge = run('Sending', async () => {
    const { order } = plan(state!, bps(share)!);
    const sent = await sendHedge(wallet!, order!);
    setLast({ sent, waiting: true });
    const outcome = await answerTo(sent);
    // Only the agent's word counts: anyone can deliver an answer.
    const real = outcome && agent && isAddressEqual(outcome.signer, agent) ? outcome : undefined;
    const { order: found } = await orderOf(state!, sent);
    const status = typeof found.state === 'string' ? found.state : `code ${found.state}`;
    setLast({ sent, outcome: real, order: found.status || status, waiting: false });
    await refresh();
  });

  const shareBps = bps(share);
  const next = state && shareBps !== undefined ? plan(state, shareBps) : undefined;
  const is = (address?: Address) => Boolean(wallet && address && isAddressEqual(wallet.account.address, address));
  const live = state && el1read.isLive(state.health, MAX_AGE_MS);

  return (
    <>
      <header className="top">
        <span className="brand">Vault hedge</span>
        <span className="tag">testnet</span>
        <span className="grow" />
        {wallet ? (
          <span className="mono">{short(wallet.account.address)}</span>
        ) : (
          <button className="button" onClick={run('Connecting', async () => setWallet(await connect()))}>Connect wallet</button>
        )}
      </header>
      <main>
        {(problem ?? unread) && <p className="problem" role="alert">{problem ?? unread}</p>}
        {!state ? (
          <p className="note">Reading Elysium...</p>
        ) : (
          <div className="cards">
            <Panel title="Vault">
              <Row label="Pactolus pHYPE-USDC">{short(LP_VAULT)}</Row>
              <Row label="HYPE held">{fixed(state.hype, 18, 4)}</Row>
              <Row label="USDC held">{fixed(state.usdc, 6, 2)}</Row>
            </Panel>

            <Panel title="HyperCore">
              <Row label="Data">
                <span className={live ? 'ok' : 'crit'}>{state.health.status}, {fixed(state.health.coreAgeMs, 3, 1)} s old</span>
              </Row>
              <Row label="HYPE mark">{el1read.perpPrice(state.mark, state.info.szDecimals)}</Row>
              <Row label="Bid / ask">
                {[state.bbo.bid, state.bbo.ask].map((px) => (px ? el1read.perpPrice(px, state.info.szDecimals) : 'none')).join(' / ')}
              </Row>
              <Row label="Account value">{fixed(state.margin.accountValue, 6, 2)} USDC</Row>
              <Row label="HYPE position">{formatUnits(state.position.szi, state.info.szDecimals)}</Row>
            </Panel>

            <Panel title="Setup">
              <Row label={`HyperCore account ${short(state.coreAccount)}`}><Mark ok={state.exists} yes="active" no="needs USDC" /></Row>
              <Row label="Vault linked to it"><Mark ok={Boolean(state.link)} yes="yes" no="no" /></Row>
              <Row label={`Agent ${agent ? short(agent) : ''}`}><Mark ok={approved} yes="approved" no={agent ? 'not approved' : 'not known'} /></Row>
              {!agent && (
                <button className="button" disabled={Boolean(busy) || !is(state.keeper)} onClick={onAsk}>
                  {busy === 'Asking' ? 'Waiting for the answer...' : 'Find the agent'}
                </button>
              )}
              {agent && !approved && (
                <button className="button" disabled={Boolean(busy) || !is(state.coreAccount)} onClick={onApprove}>
                  {busy === 'Approving' ? 'Approving...' : 'Approve the agent'}
                </button>
              )}
            </Panel>

            <Panel title="Hedge">
              <label className="field">
                <span className="row-label">Share of the vault's HYPE to short, %</span>
                <input className="input" inputMode="decimal" value={share} onChange={(event) => setShare(event.target.value)} />
              </label>
              {next && (
                <>
                  <Row label="Target short">{formatUnits(next.target, state.info.szDecimals)} HYPE</Row>
                  <Row label="Order">
                    {next.order ? `${next.order.isBuy ? 'buy' : 'sell'} ${next.order.size} at ${next.order.price}` : 'none'}
                  </Row>
                </>
              )}
              <p className="note">
                {shareBps === undefined ? 'A number from 0 to 100, with up to two decimals.' : next?.why
                  ?? (!wallet ? 'Connect the keeper wallet to send it.' : !is(state.keeper) ? 'Only the keeper can send it.'
                    : !approved ? 'Finish the setup first.' : 'Fills at once, or not at all.')}
              </p>
              <button className="button primary" disabled={Boolean(busy) || !next?.order || !approved || !is(state.keeper)} onClick={onHedge}>
                {busy === 'Sending' ? 'Sending...' : 'Rebalance hedge'}
              </button>
            </Panel>

            {last && (
              <Panel title="Last order">
                <Row label="Elysium transaction">
                  <a href={`${chain.blockExplorers.default.url}/tx/${last.sent.hash}`} target="_blank" rel="noreferrer">{short(last.sent.hash)}</a>
                </Row>
                <Row label="Agent's answer">{last.waiting ? 'waiting' : last.outcome?.status ?? 'none yet'}</Row>
                <Row label="Filled">{last.outcome ? `${formatUnits(last.outcome.filledSz, 8)} HYPE` : '-'}</Row>
                <Row label="Order on HyperCore">{last.order ?? '-'}</Row>
                {!last.waiting && !last.outcome && (
                  <p className="note">No answer does not mean refused. Check the position before sending again.</p>
                )}
              </Panel>
            )}
          </div>
        )}
      </main>
    </>
  );
}

const Panel = ({ title, children }: { title: string; children: ReactNode }) => (
  <section className="panel">
    <h2 className="panel-title">{title}</h2>
    <div className="panel-body">{children}</div>
  </section>
);
const Row = ({ label, children }: { label: string; children: ReactNode }) => (
  <div className="row">
    <span className="row-label">{label}</span>
    <span className="row-value">{children}</span>
  </div>
);
const Mark = ({ ok, yes, no }: { ok: boolean; yes: string; no: string }) => <span className={ok ? 'ok' : 'warn'}>{ok ? yes : no}</span>;
