"""Move a price toward its target with `observe_epoch`, and quote a request with `evaluate_request`.

Each epoch you report usage. If usage runs above the target share of
capacity the price rises, and if it runs below the price falls, by the
factor `exp(step_size * (usage - target) / target)`. `evaluate_request`
prices one request at the current prices without changing any state.
"""

from __future__ import annotations

import math

import pigou


def main() -> None:
    dim = pigou.ResourceDimension("input_tpm", capacity=100_000.0, target_utilization=0.75, step_size=0.125, initial_price=0.001)
    ctrl = pigou.CongestionController([dim])
    target = 75_000.0

    for usage in [95_000.0, 95_000.0, 75_000.0, 50_000.0]:
        before = ctrl.quote().resource_prices["input_tpm"]
        quote = ctrl.observe_epoch({"input_tpm": usage})
        after = quote.resource_prices["input_tpm"]
        expected = before * math.exp(0.125 * (usage - target) / target)
        print(
            f"epoch {quote.epoch}: usage {usage:>8,.0f}, price {before:.6f} -> {after:.6f}"
            f" (formula {expected:.6f}), utilization {quote.utilizations['input_tpm']:.2f}"
        )

    request = pigou.AdmissionRequest("summarize", value=5.0, demands={"input_tpm": 4_000.0}, priority_tip=0.5)
    d = ctrl.evaluate_request(request)
    print(f"quote for {d.request_id}: admitted={d.admitted}, toll {d.base_toll:.3f}, tip {d.effective_tip:.3f}, surplus {d.net_surplus:.3f}")
    print(f"epoch unchanged by the quote: {ctrl.epoch}")


if __name__ == "__main__":
    main()
