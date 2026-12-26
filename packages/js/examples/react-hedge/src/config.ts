import { createPublicClient, http, parseAbi, type Address } from 'viem';
import { kinetiqElysiumTestnet } from 'viem/chains';
import { elysiumActions } from 'df-elysium-core';

/** The vault whose HYPE is hedged: Pactolus' pHYPE-USDC on Elysium mainnet. It is only read. */
export const LP_VAULT: Address = '0x22eBB2199CDE4d79E775639ECb2c503Db00a3b65';
/** `contracts/src/HedgeVault.sol` on Elysium testnet. Put your own here. */
export const HEDGE_VAULT: Address = '0x173FfDbf80dDD3Ff025BCd63B4Cbbc52dacE1926';
/** HYPE's perp on HyperCore testnet. */
export const PERP = 135;
/** How old HyperCore data may be. The contract has the same limit. */
export const MAX_AGE_MS = 5_000;
export const HYPERCORE_API = 'https://api.hyperliquid-testnet.xyz';

export const chain = kinetiqElysiumTestnet;
const retry = { retryCount: 5, retryDelay: 600 };
/**
 * `multicall` puts all reads of one moment in one `eth_call`, EL1Read's too. The public node refuses more
 * than a few calls at once, so without it a page like this one does not load.
 */
export const testnet = createPublicClient({ chain, batch: { multicall: true }, transport: http(undefined, retry) })
  .extend(elysiumActions);
export const mainnet = createPublicClient({ transport: http('https://rpc.elysium.kinetiq.xyz', retry) });

export const lpAbi = parseAbi(['function getTotalAmounts() view returns (uint256 hype, uint256 usdc)']);
export const hedgeAbi = parseAbi([
  'function keeper() view returns (address)',
  'function coreAccount() view returns (address)',
  'function maxSize() view returns (uint64)',
  'function CALLBACK_GAS() view returns (uint64)',
  'function hedge(bytes payload, uint64 gasPrice) payable returns (bytes32)',
  'function ask(uint64 gasPrice) payable returns (bytes32)',
  'event Answered(bytes32 indexed intent, uint8 status)',
  'error NotKeeper()',
  'error NotAllowed()',
]);
