import os
from collections import OrderedDict

# NOTE: Transformer model with forward pass
class Transformer:
    def __init__(self, d_model: int):
        self.d_model = d_model
        self.layers = []

    def forward(self, x):
        return self._process(x)

    def _process(self, x):
        for layer in self.layers:
            x = layer(x)
        return x

class Encoder(Transformer):
    def encode(self, tokens):
        return self.forward(tokens)

def build_model(config):
    model = Transformer(d_model=config.get("d_model", 512))
    return model
