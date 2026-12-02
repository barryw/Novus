/*-
 * SPDX-License-Identifier: BSD-2-Clause
 *
 * Copyright (c) 2009-2013 Steven G. Kargl
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions
 * are met:
 * 1. Redistributions of source code must retain the above copyright
 *    notice unmodified, this list of conditions, and the following
 *    disclaimer.
 * 2. Redistributions in binary form must reproduce the above copyright
 *    notice, this list of conditions and the following disclaimer in the
 *    documentation and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY EXPRESS OR
 * IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES
 * OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
 * IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT,
 * INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
 * NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
 * DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
 * THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
 * THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 *
 * Optimized by Bruce D. Evans.
 */
// Port of FreeBSD lib/msun/ld128/k_expl.h and s_expl.c.

use super::scalbn::scalbnf128;

const TABLE: [(f128, f128); 128] = [
    (f128::from_bits(0x3fff0000000000000000000000000000), f128::from_bits(0x00000000000000000000000000000000)),
    (f128::from_bits(0x3fff0163da9fb33356d84a66ae000000), f128::from_bits(0x3fa49b6e6fd2001f60261b05f120203c)),
    (f128::from_bits(0x3fff02c9a3e778060ee6f7caca000000), f128::from_bits(0x3fa53de8a6f7a4f5c28b2af172e26e84)),
    (f128::from_bits(0x3fff04315e86e7f84bd738f9a2000000), f128::from_bits(0x3fa2b48fcdda0817697f80b5ec8abd37)),
    (f128::from_bits(0x3fff059b0d31585743ae7c548e000000), f128::from_bits(0x3fa66d19482ffca7c692befbe975f094)),
    (f128::from_bits(0x3fff0706b29ddf6ddc6dc403a8000000), f128::from_bits(0x3fa7d87b27ed07cb8b092ac75e311753)),
    (f128::from_bits(0x3fff0874518759bc808c35f25c000000), f128::from_bits(0x3fa79427fa2b041b2d6829d8993a0d01)),
    (f128::from_bits(0x3fff09e3ecac6f3834521e060c000000), f128::from_bits(0x3fa56135add2e8b808f69cc39ff32dd6)),
    (f128::from_bits(0x3fff0b5586cf9890f6298b92b6000000), f128::from_bits(0x3fa71842a98364291408b3ceb0a2a2bb)),
    (f128::from_bits(0x3fff0cc922b7247f7407b705b8000000), f128::from_bits(0x3fa627b8bd1558ac9cdfc5de3a863fb3)),
    (f128::from_bits(0x3fff0e3ec32d3d1a2020742e4e000000), f128::from_bits(0x3fa78af6a552ac4b358b1129e9f966a4)),
    (f128::from_bits(0x3fff0fb66affed31af232091dc000000), f128::from_bits(0x3fa78a1426514e0b627bda694a400a27)),
    (f128::from_bits(0x3fff11301d0125b50a4ebbf1ae000000), f128::from_bits(0x3fa6b26319d58b988f562cddcae84e2f)),
    (f128::from_bits(0x3fff12abdc06c31cbfb92bad32000000), f128::from_bits(0x3fa535a38bdc9c2f7df3b7e53ac72e06)),
    (f128::from_bits(0x3fff1429aaea92ddfb34101942000000), f128::from_bits(0x3fa7b2586d01844b389bea7aedd221d4)),
    (f128::from_bits(0x3fff15a98c8a58e512480d573c000000), f128::from_bits(0x3fa7d5613bf92a2b618ee31b376c2689)),
    (f128::from_bits(0x3fff172b83c7d517adcdf7c8c4000000), f128::from_bits(0x3fa70eb14a792035509ff7d758693f24)),
    (f128::from_bits(0x3fff18af9388c8de9bbbf70b9a000000), f128::from_bits(0x3fa4e1282e4be008172f8908ca0e9420)),
    (f128::from_bits(0x3fff1a35beb6fcb753cb698f68000000), f128::from_bits(0x3fa72d1c835a6c30724d5cfae31b84e5)),
    (f128::from_bits(0x3fff1bbe084045cd39ab1e72b4000000), f128::from_bits(0x3fa509f8d7e6b2d5f91ce45546686d12)),
    (f128::from_bits(0x3fff1d4873168b9aa7805b8028000000), f128::from_bits(0x3fa6321e0f53168440dc8c2cd9e0a3ae)),
    (f128::from_bits(0x3fff1ed5022fcd91cb8819ff60000000), f128::from_bits(0x3fa7121d1e504d36c47474c9b7de6067)),
    (f128::from_bits(0x3fff2063b88628cd63b8eeb028000000), f128::from_bits(0x3fa750929d0fc487d21c2b84004264de)),
    (f128::from_bits(0x3fff21f49917ddc962552fd292000000), f128::from_bits(0x3fa6297b696c3d4c48ef9543b9d04774)),
    (f128::from_bits(0x3fff2387a6e75623866c1fadb0000000), f128::from_bits(0x3fa7c15cb593b0328566902df69e4de2)),
    (f128::from_bits(0x3fff251ce4fb2a63f3582ab7de000000), f128::from_bits(0x3fa63d2902353915fb9ef2d26978ca5a)),
    (f128::from_bits(0x3fff26b4565e27cdd257a67328000000), f128::from_bits(0x3fa3d3b249dce4e9186ddd5ff44e6b08)),
    (f128::from_bits(0x3fff284dfe1f5638096cf15cf0000000), f128::from_bits(0x3fa4e504b3fed517296be40837971316)),
    (f128::from_bits(0x3fff29e9df51fdee12c25d15f4000000), f128::from_bits(0x3fa7a24aa3bca890ac08d203fed80a07)),
    (f128::from_bits(0x3fff2b87fd0dad98ffddea4652000000), f128::from_bits(0x3fa78fcab88442fdc3cb6de4519165ed)),
    (f128::from_bits(0x3fff2d285a6e4030b40091d536000000), f128::from_bits(0x3fa6a0ea708b13839a367c80314d6269)),
    (f128::from_bits(0x3fff2ecafa93e2f5611ca0f45c000000), f128::from_bits(0x3fa7523833af611bdcda253c554cf278)),
    (f128::from_bits(0x3fff306fe0a31b7152de8d5a46000000), f128::from_bits(0x3fa482e42f6f65e139a1b14fa8178d79)),
    (f128::from_bits(0x3fff32170fc4cd8313539cf1c2000000), f128::from_bits(0x3fa7008f86dde3220ae17a005b6412be)),
    (f128::from_bits(0x3fff33c08b26416ff4c9c8610c000000), f128::from_bits(0x3fa796696bf95d1593039539d94d662b)),
    (f128::from_bits(0x3fff356c55f929ff0c94623476000000), f128::from_bits(0x3fa4b9d79c6b6c6b7ca8364dde49e5e0)),
    (f128::from_bits(0x3fff371a7373aa9caa7145502e000000), f128::from_bits(0x3fa74547987e3e12516bf9c699be432f)),
    (f128::from_bits(0x3fff38cae6d05d86585a9cb0d8000000), f128::from_bits(0x3fa7bed0c853bd30a02790931eb2e8f0)),
    (f128::from_bits(0x3fff3a7db34e59ff6ea1bc9298000000), f128::from_bits(0x3fa7e0a1d336163fe2f852ceeb134067)),
    (f128::from_bits(0x3fff3c32dc313a8e484001f228000000), f128::from_bits(0x3fa66b1e6eebc0d56cc6a6003f5d3f94)),
    (f128::from_bits(0x3fff3dea64c12342235b41223e000000), f128::from_bits(0x3fa33d773fba2cb82b8244267c54443f)),
    (f128::from_bits(0x3fff3fa4504ac801ba0bf701aa000000), f128::from_bits(0x3fa5060cbee307236f7fcb1264279b18)),
    (f128::from_bits(0x3fff4160a21f72e29f84325b8e000000), f128::from_bits(0x3fa73db61fb352f0540e6ba05634413e)),
    (f128::from_bits(0x3fff431f5d950a896dc7044394000000), f128::from_bits(0x3fa30ccec81e24b0caff7581ef4127f7)),
    (f128::from_bits(0x3fff44e086061892d03136f408000000), f128::from_bits(0x3fa7df019fbd4f3b48709b78591d5cb5)),
    (f128::from_bits(0x3fff46a41ed1d005772512f458000000), f128::from_bits(0x3fa7229d97df404ff21f39c1b594d3a8)),
    (f128::from_bits(0x3fff486a2b5c13cd013c1a3b68000000), f128::from_bits(0x3fa7062f03c3dd75ce8757f780e6ec99)),
    (f128::from_bits(0x3fff4a32af0d7d3de672d8bcf4000000), f128::from_bits(0x3fa5be56191876c761e2c74522f4f32e)),
    (f128::from_bits(0x3fff4bfdad5362a271d4397afe000000), f128::from_bits(0x3fa6885c41c06c7745c2b38af3f05c96)),
    (f128::from_bits(0x3fff4dcb299fddd0d63b36ef1a000000), f128::from_bits(0x3fa63c19890964b4aacda17abeb15a47)),
    (f128::from_bits(0x3fff4f9b2769d2ca6ad33d8b68000000), f128::from_bits(0x3fa7aa073ee55e028497a329a7333dba)),
    (f128::from_bits(0x3fff516daa2cf6641c112f52c8000000), f128::from_bits(0x3fa5360886439c608985df5d8234800e)),
    (f128::from_bits(0x3fff5342b569d4f81df0a83c48000000), f128::from_bits(0x3fa7d86a63f4e672a3e429805b049465)),
    (f128::from_bits(0x3fff551a4ca5d920ec52ec6202000000), f128::from_bits(0x3fa50d3299c991771b049359866a1d5d)),
    (f128::from_bits(0x3fff56f4736b527da66ecb0046000000), f128::from_bits(0x3fa764eb3c00f2f5ab3d801d7cc7272d)),
    (f128::from_bits(0x3fff58d12d497c7fd252bc2b72000000), f128::from_bits(0x3fa743bcf2ec936a970d9cc266f0072f)),
    (f128::from_bits(0x3fff5ab07dd48542958c930150000000), f128::from_bits(0x3fa791eb345d88d7c81280e069fbdb63)),
    (f128::from_bits(0x3fff5c9268a5946b701c4b1b80000000), f128::from_bits(0x3fa76986a203d84e6a4a92f179e71889)),
    (f128::from_bits(0x3fff5e76f15ad21486e9be4c20000000), f128::from_bits(0x3fa4ccbb35032a4502c14f429ded95a9)),
    (f128::from_bits(0x3fff605e1b976dc08b076f592a000000), f128::from_bits(0x3fa521b8ecd3ab46d1da77e19ee72273)),
    (f128::from_bits(0x3fff6247eb03a5584b1f0fa06e000000), f128::from_bits(0x3fa7d2da42bb1ceaf9f732275b8aef30)),
    (f128::from_bits(0x3fff6434634ccc31fc76f8714c000000), f128::from_bits(0x3fa53b6693904000c1c40e8633de9b82)),
    (f128::from_bits(0x3fff66238825522249127d9e28000000), f128::from_bits(0x3fa7b8f314a337f4dc0a3adf1787ff74)),
    (f128::from_bits(0x3fff68155d44ca973081c57226000000), f128::from_bits(0x3fa7b9f32706bfe4e627d809a85dcc66)),
    (f128::from_bits(0x3fff6a09e667f3bcc908b2fb12000000), f128::from_bits(0x3fa766ea957d3e3adec17512775099da)),
    (f128::from_bits(0x3fff6c012750bdabeed76a9980000000), f128::from_bits(0x3fa2e9e67fbd7161d9b06220deaf67a0)),
    (f128::from_bits(0x3fff6dfb23c651a2ef220e2cbe000000), f128::from_bits(0x3fa3bbaa834b3f11577ceefbe6c1c411)),
    (f128::from_bits(0x3fff6ff7df9519483cf87e1b4e000000), f128::from_bits(0x3fa73e213bff9b702d5aa477c12523ce)),
    (f128::from_bits(0x3fff71f75e8ec5f73dd2370f2e000000), f128::from_bits(0x3fa6e159ad968696ac5b3d14415bb4c9)),
    (f128::from_bits(0x3fff73f9a48a58173bd5c9a4e6000000), f128::from_bits(0x3fa615623055c42fe74ed02eb2aa7d08)),
    (f128::from_bits(0x3fff75feb564267c8bf6e9aa32000000), f128::from_bits(0x3fa7a48b27071805e61a17b954a2dad8)),
    (f128::from_bits(0x3fff780694fde5d3f619ae0280000000), f128::from_bits(0x3fa60b1657657b9f0d9a11c6bf60981e)),
    (f128::from_bits(0x3fff7a11473eb0186d7d51023e000000), f128::from_bits(0x3fa76cda1f5ef42b66977960531e821b)),
    (f128::from_bits(0x3fff7c1ed0130c1327c4933444000000), f128::from_bits(0x3fa7937562b2dc933d44fc828efd4c9c)),
    (f128::from_bits(0x3fff7e2f336cf4e62105d02ba0000000), f128::from_bits(0x3fa75797e170a1427f8fcdf5f3906108)),
    (f128::from_bits(0x3fff80427543e1a11b60de6764000000), f128::from_bits(0x3fa6346a9d4e0d71c9b16e314ce57ef9)),
    (f128::from_bits(0x3fff82589994cce128acf88afa000000), f128::from_bits(0x3fa66694021ed5acb977581ea65a737c)),
    (f128::from_bits(0x3fff8471a4623c7acce52f6b96000000), f128::from_bits(0x3fa7c64095370f51f48817914dd78665)),
    (f128::from_bits(0x3fff868d99b4492ec80e41d90a000000), f128::from_bits(0x3fa684a2e0e909ae7e26df6aef2cad6e)),
    (f128::from_bits(0x3fff88ac7d98a669966530bcde000000), f128::from_bits(0x3fa72d4e9d61283ef385de170ab20f96)),
    (f128::from_bits(0x3fff8ace5422aa0db5ba7c55a0000000), f128::from_bits(0x3fa792c9bb3e6ed61f2733304a346d8f)),
    (f128::from_bits(0x3fff8cf3216b5448bef2aa1cd0000000), f128::from_bits(0x3fa761c55d84a9848f8c453b3ca8c946)),
    (f128::from_bits(0x3fff8f1ae991577362b982745c000000), f128::from_bits(0x3fa5cbb6013bf26d2b85162ba5182675)),
    (f128::from_bits(0x3fff9145b0b91ffc588a61b468000000), f128::from_bits(0x3fa7f6b70e01c2a90229a4c4309ea719)),
    (f128::from_bits(0x3fff93737b0cdc5e4f4501c3f2000000), f128::from_bits(0x3fa550288b4bf12bd606d8fa0c9bbfa7)),
    (f128::from_bits(0x3fff95a44cbc8520ee9b483694000000), f128::from_bits(0x3fa7a0fc6f7c7d61b2b3a22a0eab2cad)),
    (f128::from_bits(0x3fff97d829fde4e4f8b9e920f8000000), f128::from_bits(0x3fa71e8bd7edb9d7144b6f6818084cc7)),
    (f128::from_bits(0x3fff9a0f170ca07b9ba3109b8c000000), f128::from_bits(0x3fa519cdefac6787ab69a0974f155d0a)),
    (f128::from_bits(0x3fff9c49182a3f0901c7c46b06000000), f128::from_bits(0x3fa71f2be58ddade50c217186c90b457)),
    (f128::from_bits(0x3fff9e86319e323231824ca78e000000), f128::from_bits(0x3fa5931b8043e4b020aeeb7ebd8173f5)),
    (f128::from_bits(0x3fffa0c667b5de564b29ada8b8000000), f128::from_bits(0x3fa695669354084551b4fa8a25db58a9)),
    (f128::from_bits(0x3fffa309bec4a2d3358c171f76000000), f128::from_bits(0x3fa70daad547fa22c26d168ea762d854)),
    (f128::from_bits(0x3fffa5503b23e255c8b424491c000000), f128::from_bits(0x3fa65f0f7900a1480a702e07def95fea)),
    (f128::from_bits(0x3fffa799e1330b3586f2dfb2b0000000), f128::from_bits(0x3fa758f1a98796ce8908ae852236ca94)),
    (f128::from_bits(0x3fffa9e6b5579fdbf43eb243bc000000), f128::from_bits(0x3fa7ff4c4c58b571cf465caf07b4b9f5)),
    (f128::from_bits(0x3fffac36bbfd3f379c0db966a2000000), f128::from_bits(0x3fa71265fc73e480712d20f8597a8e7b)),
    (f128::from_bits(0x3fffae89f995ad3ad5e8734d16000000), f128::from_bits(0x3fa773205a7fbc3ae675ea440b162d6c)),
    (f128::from_bits(0x3fffb0e07298db66590842acde000000), f128::from_bits(0x3fa7c6f6ca0e5dcae2aafffa7a0554cb)),
    (f128::from_bits(0x3fffb33a2b84f15faf6bfd0e7a000000), f128::from_bits(0x3fa7d947c2575781dbb49b1237c87b6e)),
    (f128::from_bits(0x3fffb59728de559398e3881110000000), f128::from_bits(0x3fa764873c7171fefc410416be0a6525)),
    (f128::from_bits(0x3fffb7f76f2fb5e46eaa7b081a000000), f128::from_bits(0x3fa66a78a6a99120786adc96c4b55985)),
    (f128::from_bits(0x3fffba5b030a10649840cb3c6a000000), f128::from_bits(0x3fa6eb68fe52e406eafc398dd5b9175a)),
    (f128::from_bits(0x3fffbcc1e904bc1d2247ba0f44000000), f128::from_bits(0x3fa7b3d08cd0b20287092bd59be4ad98)),
    (f128::from_bits(0x3fffbf2c25bd71e088408d7024000000), f128::from_bits(0x3fa718e3449fa073b356766dfb568ff4)),
    (f128::from_bits(0x3fffc199bdd85529c2220cb12a000000), f128::from_bits(0x3fa22374ccf28892c946ccc24800872e)),
    (f128::from_bits(0x3fffc40ab5fffd07a6d14df820000000), f128::from_bits(0x3fa6e30514a6cdfa70f4f7baa99bee60)),
    (f128::from_bits(0x3fffc67f12e57d14b4a2137fd2000000), f128::from_bits(0x3fa2e56603bb3cd62a34da3f3ababea4)),
    (f128::from_bits(0x3fffc8f6d9406e7b511acbc488000000), f128::from_bits(0x3fa17110b76d560805c7cc6767941daa)),
    (f128::from_bits(0x3fffcb720dcef90691503cbd1e000000), f128::from_bits(0x3fa6293b6ec3b2ab358196dba7dab33c)),
    (f128::from_bits(0x3fffcdf0b555dc3f9c44f8958e000000), f128::from_bits(0x3fa7ac51be515f8c58bdfb6f5740a3a4)),
    (f128::from_bits(0x3fffd072d4a07897b8d0f22f20000000), f128::from_bits(0x3fa7a158e18fbbfc625f09f4cca40874)),
    (f128::from_bits(0x3fffd2f87080d89f18ade12398000000), f128::from_bits(0x3fa63d4404b698acaa7eb9bdc99248e5)),
    (f128::from_bits(0x3fffd5818dcfba48725da05aea000000), f128::from_bits(0x3fa766e0dca9f589f559c0876ff23830)),
    (f128::from_bits(0x3fffd80e316c98397bb84f9d04000000), f128::from_bits(0x3fa6100bf097d8c29bc4d3201bbf31a5)),
    (f128::from_bits(0x3fffda9e603db3285708c01a5a000000), f128::from_bits(0x3fa76d4c97f6246f0ec614ec95c99392)),
    (f128::from_bits(0x3fffdd321f301b4604b695de3c000000), f128::from_bits(0x3fa18c28e4c854a678c353edcd40f0d2)),
    (f128::from_bits(0x3fffdfc97337b9b5eb968cac38000000), f128::from_bits(0x3fa7ed291b7225a944efd5bb5524b927)),
    (f128::from_bits(0x3fffe264614f5a128a12761fa0000000), f128::from_bits(0x3fa77ada6467e77f73bf65e04c95e29d)),
    (f128::from_bits(0x3fffe502ee78b3ff6273d13014000000), f128::from_bits(0x3fa73991e8f49659e1693be17ae1d2f9)),
    (f128::from_bits(0x3fffe7a51fbc74c834b548b282000000), f128::from_bits(0x3fa723786758a84f4956354634a416ce)),
    (f128::from_bits(0x3fffea4afa2a490d9858f73a18000000), f128::from_bits(0x3fa6ebb6603f0dbd440c219ddc27d6f7)),
    (f128::from_bits(0x3fffecf482d8e67f08db0312fa000000), f128::from_bits(0x3fa7949cef462010bb4bc4ce72a900df)),
    (f128::from_bits(0x3fffefa1bee615a27771fd21a8000000), f128::from_bits(0x3fa72dac1f6dd5d229ff68e46f27e3df)),
    (f128::from_bits(0x3ffff252b376bba974e8696fc2000000), f128::from_bits(0x3fa76390d4c6ad5476b5162f40e1d9a9)),
    (f128::from_bits(0x3ffff50765b6e4540674f84b76000000), f128::from_bits(0x3fa44315d7fcc8006fe21a95d14dc484)),
    (f128::from_bits(0x3ffff7bfdad9cbe138913b4bfe000000), f128::from_bits(0x3fa5caf6571739ca03e9348d128fd586)),
    (f128::from_bits(0x3ffffa7c1819e90d82e90a7e74000000), f128::from_bits(0x3fa664c783b80c186deeca16981e4675)),
    (f128::from_bits(0x3ffffd3c22b8f71f10975ba4b2000000), f128::from_bits(0x3fa72bcf3a5e12d269d8ad7c1a4a8875)),
];

pub fn expf128(x: f128) -> f128 {
    const OVERFLOW: f128 = 11356.523406294143949491931077970763428_f128;
    const UNDERFLOW: f128 = -11433.462743336297878837243843452621503_f128;
    const L1: f128 = f128::from_bits(0x3ff762e42fefa39ef35793c768000000);
    const INV_L: f64 = 1.8466496523378731e+2;
    const L2: f64 = -1.0253670638894731e-29;
    const A2: f128 = 0.5;
    const A3: f128 = 1.66666666666666666666666666651085500e-1_f128;
    const A4: f128 = 4.16666666666666666666666666425885320e-2_f128;
    const A5: f128 = 8.33333333333333333334522877160175842e-3_f128;
    const A6: f128 = 1.38888888888888888889971139751596836e-3_f128;
    const A7: f64 = 1.9841269841269470e-4;
    const A8: f64 = 2.4801587301585286e-5;
    const A9: f64 = 2.7557324277411235e-6;
    const A10: f64 = 2.7557333722375069e-7;

    let exp = ((x.to_bits() >> 112) & 0x7fff) as i32;
    if exp == 0x7fff {
        return if x.is_sign_negative() && x.is_infinite() { 0.0 } else { x + x };
    }
    if x > OVERFLOW {
        return f128::INFINITY;
    }
    if x < UNDERFLOW {
        return 0.0;
    }
    if exp < 0x3fff - 114 {
        return 1.0 + x;
    }

    let n = super::roundeven::roundeven((x as f64) * INV_L) as i32;
    let k = n >> 7;
    let (hi, lo) = TABLE[(n as u32 & 127) as usize];
    let r1 = x - (n as f128) * L1;
    let r2 = (n as f128) * -(L2 as f128);
    let r = r1 + r2;
    let dr = r as f64;
    let tail = (((A10 * dr + A9) * dr + A8) * dr + A7) * dr;
    let mut p = A6 + tail as f128;
    p = A5 + r * p;
    p = A4 + r * p;
    p = A3 + r * p;
    p = A2 + r * p;
    let q = r2 + r * r * p;
    let t = hi + lo;
    let sum = hi + (lo + t * (q + r1));
    scalbnf128(sum, k)
}

pub fn expm1f128(x: f128) -> f128 {
    if x == 0.0 {
        return x;
    }
    if x.abs() >= 0.25f128 {
        return expf128(x) - 1.0f128;
    }

    // Horner form of (exp(x) - 1 - x) / x^2 on [-1/4, 1/4].
    const COEFFICIENTS: [f128; 26] = [
        f128::from_bits(0x3fa1d1ab1c2dccea320a9a18f15d4277),
        f128::from_bits(0x3fa688e85fc6a4e59a38f2050ba6b015),
        f128::from_bits(0x3fab3f3ccdd165fa8d4e44a419776f11),
        f128::from_bits(0x3faff2cf01972f577cca4b4067ca9d8a),
        f128::from_bits(0x3fb4761b413163819d97b8704dd7f628),
        f128::from_bits(0x3fb90ce396db7f8529450c90b7f338ec),
        f128::from_bits(0x3fbd71b8ef6dcf5718bef146fcee6e45),
        f128::from_bits(0x3fc1e542ba402022507a9cad2bf8f0bb),
        f128::from_bits(0x3fc62f49b4681415724ca1ec3b7b9675),
        f128::from_bits(0x3fca6827863b97d977bb004886a2c2ab),
        f128::from_bits(0x3fce952c77030ad4a6b2605197771b00),
        f128::from_bits(0x3fd2ae7f3e733b81f11d8656b0ee8cb0),
        f128::from_bits(0x3fd6ae7f3e733b81f11d8656b0ee8cb0),
        f128::from_bits(0x3fda93974a8c07c9d20badf145dfa3e5),
        f128::from_bits(0x3fde6124613a86d097ca38331d23af68),
        f128::from_bits(0x3fe21eed8eff8d897b544da987acfe85),
        f128::from_bits(0x3fe5ae64567f544e38fe747e4b837dc7),
        f128::from_bits(0x3fe927e4fb7789f5c72ef016d3ea6679),
        f128::from_bits(0x3fec71de3a556c7338faac1c88e50017),
        f128::from_bits(0x3fefa01a01a01a01a01a01a01a01a01a),
        f128::from_bits(0x3ff2a01a01a01a01a01a01a01a01a01a),
        f128::from_bits(0x3ff56c16c16c16c16c16c16c16c16c17),
        f128::from_bits(0x3ff81111111111111111111111111111),
        f128::from_bits(0x3ffa5555555555555555555555555555),
        f128::from_bits(0x3ffc5555555555555555555555555555),
        f128::from_bits(0x3ffe0000000000000000000000000000),
    ];
    let mut polynomial = COEFFICIENTS[0];
    for coefficient in &COEFFICIENTS[1..] {
        polynomial = *coefficient + x * polynomial;
    }
    x + x * x * polynomial
}

pub fn exp2f128(x: f128) -> f128 {
    if x.is_nan() {
        return x + x;
    }
    if x >= 16384.0f128 {
        return f128::INFINITY;
    }
    if x <= -16495.0f128 {
        return 0.0;
    }
    let exponent = x as i32;
    let fraction = x - exponent as f128;
    scalbnf128(expf128(fraction * core::f128::consts::LN_2), exponent)
}
