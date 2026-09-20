"""Cast an FP16 ONNX graph back to FP32 for a latency comparison.

Used to answer one question: is a slow CPU voice frontend slow because of FP16
emulation, or because of the graph shape itself? The cast is approximate (the
weights already went through one FP32 -> FP16 round trip), which is acceptable
for a timing comparison but not for shipping.

Usage:

    python bert_fp16_to_fp32.py <input.onnx> <output.onnx>
"""

import sys

import numpy as np
import onnx
from onnx import numpy_helper

FLOAT16 = onnx.TensorProto.FLOAT16
FLOAT = onnx.TensorProto.FLOAT


def cast_graph_to_fp32(model: onnx.ModelProto) -> onnx.ModelProto:
    graph = model.graph

    for initializer in graph.initializer:
        if initializer.data_type != FLOAT16:
            continue
        array = numpy_helper.to_array(initializer)
        fp32 = numpy_helper.from_array(array.astype(np.float32), initializer.name)
        initializer.CopyFrom(fp32)

    def retype(value_info):
        tensor_type = value_info.type.tensor_type
        if tensor_type.elem_type == FLOAT16:
            tensor_type.elem_type = FLOAT

    for value_info in list(graph.input) + list(graph.output) + list(graph.value_info):
        retype(value_info)

    # A Cast node keeps its original target type, so casting the weights alone
    # would leave the graph inconsistent. Retarget every FP16 cast.
    for node in graph.node:
        if node.op_type != "Cast":
            continue
        for attribute in node.attribute:
            if attribute.name == "to" and attribute.i == FLOAT16:
                attribute.i = FLOAT

    model.opset_import[0].version = max(model.opset_import[0].version, 13)
    return model


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit("usage: bert_fp16_to_fp32.py <input.onnx> <output.onnx>")
    source, target = sys.argv[1], sys.argv[2]

    model = onnx.load(source)
    cast_graph_to_fp32(model)
    onnx.save(model, target)

    remaining = sum(1 for init in model.graph.initializer if init.data_type == FLOAT16)
    print(f"wrote {target} (initializers still fp16: {remaining})")


if __name__ == "__main__":
    main()
