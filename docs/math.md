# pigou: Mathematical Specification

> Looking for the plain-English overview? See [../README.md](../README.md) or [how-it-works.md](./how-it-works.md).

1. **Multiplicative EIP-1559 / Kelly Shadow-Price Dynamics:**
   $$\lambda_{r, t+1} = \operatorname{clamp}\!\left(\lambda_{r, t} \exp\!\left(\eta_r \frac{u_{r,t} - \rho_r^* C_r}{\rho_r^* C_r}\right),\; \lambda_{r,\min},\; \lambda_{r,\max}\right)$$
   Updated strictly from *admitted* usage $u_{r, t} \le C_r$ (Roughgarden 2021 sybil-resistance: spoofed rejected bids cannot manipulate base fees).
2. **Pinhas Naor (1969) Exact M/M/1 Queue Regulation (`naor_toll`):**
   Maximizes steady-state social welfare $W(n) = R \Lambda (1 - P_n) - c_w L(n)$ over integer cutoffs $n \le n_{\text{self}} = \lfloor R\mu / c_w \rfloor$ via discrete-concave binary search with overflow-free state-reversal symmetry ($r = 1/\rho$ for $\rho > 1$).
3. **Kelly Proportional-Fairness Water-Filling (`kelly_allocate`):**
   Solves $\max_x \sum_i w_i \ln x_i$ subject to $\sum_i x_i \le C$ and $x_i \in [\underline{x}_i, \overline{x}_i]$.

---
