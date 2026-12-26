import { createWalletClient, custom, type EIP1193Provider } from 'viem';
import { chain } from './config';

declare global {
  interface Window {
    ethereum?: EIP1193Provider;
  }
}

export type Wallet = Awaited<ReturnType<typeof connect>>;

/** The browser's wallet, on Elysium testnet. */
export async function connect() {
  if (!window.ethereum) throw new Error('No wallet found in this browser');
  const transport = custom(window.ethereum);
  const [account] = await createWalletClient({ chain, transport }).requestAddresses();
  if (!account) throw new Error('The wallet gave no account');
  const wallet = createWalletClient({ account, chain, transport });
  if ((await wallet.getChainId()) !== chain.id) {
    await wallet.switchChain({ id: chain.id }).catch(async () => {
      await wallet.addChain({ chain });
      await wallet.switchChain({ id: chain.id });
    });
  }
  return wallet;
}
