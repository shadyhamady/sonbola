import { type ReactNode, useState } from 'react';
import { Box, Flex } from '@mantine/core';
import { useMutate } from '../lib/useMutate';
import { useMoney } from '../lib/useSettings';
import { createSale, type LocalSale, usePosView } from './api';
import { Cart } from './Cart';
import { CloseShiftModal } from './CloseShiftModal';
import { InfoModal } from './InfoModal';
import { OpenShiftModal } from './OpenShiftModal';
import { ProductGrid } from './ProductGrid';
import { ShiftBar } from './ShiftBar';

export type CartMap = Map<number, number>;

export function PosScreen({ banner }: { banner: ReactNode }) {
  const { fmt } = useMoney();
  const { data: view } = usePosView();
  const [cart, setCart] = useState<CartMap>(() => new Map());
  /** The cart emptied by «إفراغ السلة», restorable until something is added. */
  const [clearedCart, setClearedCart] = useState<CartMap | null>(null);
  const [openShiftOpened, setOpenShiftOpened] = useState(false);
  const [closeShiftOpened, setCloseShiftOpened] = useState(false);
  const [infoOpened, setInfoOpened] = useState(false);
  const sale = useMutate(createSale, (s: LocalSale) => `تمت عملية البيع — ${fmt(s.totalMilli)}`, () => {
    setClearedCart(null);
    setCart(new Map());
  });

  const products = view?.products ?? [];
  const shift = view?.shift ?? null;
  const setQty = (productId: number, qty: number) => {
    // Weight/volume quantities step by 1 from a fractional start; keep 3 decimals so float sums stay exact.
    const q = Math.round(qty * 1000) / 1000;
    setClearedCart(null);
    setCart((prev) => {
      const next = new Map(prev);
      if (q <= 0) next.delete(productId);
      else next.set(productId, q);
      return next;
    });
  };

  const byId = new Map(products.map((p) => [p.id, p]));
  // Each line rounds to whole milli, matching the backend.
  const totalMilli = [...cart].reduce((sum, [id, qty]) => sum + Math.round((byId.get(id)?.priceMilli ?? 0) * qty), 0);
  const canCheckout = [...cart.keys()].some((id) => byId.has(id)) && !!shift;
  const checkout = () => {
    if (canCheckout && !sale.isPending) sale.mutate([...cart].map(([productId, qty]) => ({ productId, qty })));
  };
  const lastSale = view?.sales.find((s) => !s.voided && s.uuid) ?? null;

  return (
    // No text selection on a touch counter screen: a long press would select text instead of acting.
    <Flex direction="column" h="100vh" style={{ overflow: 'hidden', background: '#f8f8fb', userSelect: 'none', WebkitUserSelect: 'none' }}>
      <ShiftBar
        shift={shift}
        onOpenShift={() => setOpenShiftOpened(true)}
        onCloseShift={() => setCloseShiftOpened(true)}
        onInfo={() => setInfoOpened(true)}
      />
      {banner}
      <Flex style={{ flex: 1, minHeight: 0 }}>
        <Box style={{ flex: 1, minWidth: 0, position: 'relative' }}>
          <ProductGrid
            products={products}
            categories={view?.categories ?? []}
            cart={cart}
            loading={!view}
            shiftOpen={!!shift}
            onAdd={(productId) => setQty(productId, (cart.get(productId) ?? 0) + 1)}
            onSetQty={setQty}
            onOpenShift={() => setOpenShiftOpened(true)}
          />
        </Box>
        <Box w={360} style={{ flexShrink: 0, borderInlineStart: '1px solid #ececf1' }}>
          <Cart
            products={products}
            cart={cart}
            totalMilli={totalMilli}
            onSetQty={setQty}
            onClear={() => {
              setClearedCart(cart);
              setCart(new Map());
            }}
            canRestore={!!clearedCart}
            onRestore={() => {
              if (clearedCart) setCart(clearedCart);
              setClearedCart(null);
            }}
            onCheckout={checkout}
            canCheckout={canCheckout}
            checkingOut={sale.isPending}
            lastSale={lastSale}
          />
        </Box>
      </Flex>
      <OpenShiftModal opened={openShiftOpened} onClose={() => setOpenShiftOpened(false)} />
      <CloseShiftModal opened={closeShiftOpened} shift={shift} onClose={() => setCloseShiftOpened(false)} />
      <InfoModal opened={infoOpened} onClose={() => setInfoOpened(false)} />
    </Flex>
  );
}
