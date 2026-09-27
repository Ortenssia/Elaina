"""Create a separate precision candidate without replacing validated assets."""
import argparse
import copy
import json
from pathlib import Path

import onnx

from prepare_assets import digest


def convert_pointwise(model):
    """Replace eligible ungrouped 1x1 Conv with equivalent FP32 MatMul + Add."""
    import numpy as np
    weights = {value.name: value for value in model.graph.initializer}
    overridable = {value.name for value in model.graph.input}
    nodes, added, count = [], [], 0
    for node in model.graph.node:
        attrs = {attr.name: onnx.helper.get_attribute_value(attr) for attr in node.attribute}
        weight = weights.get(node.input[1]) if node.op_type == "Conv" else None
        eligible = (weight is not None and len(weight.dims) == 3 and weight.dims[-1] == 1
                    and weight.name not in overridable
                    and attrs.get("group", 1) == 1 and attrs.get("strides", [1]) == [1]
                    and attrs.get("dilations", [1]) == [1] and not any(attrs.get("pads", [0, 0]))
                    and attrs.get("auto_pad", b"NOTSET") in (b"NOTSET", b"VALID")
                    and (len(node.input) < 3 or (node.input[2] in weights and node.input[2] not in overridable)))
        if not eligible:
            nodes.append(node)
            continue
        prefix = f"elaina_pointwise_{count}"
        matrix = np.ascontiguousarray(onnx.numpy_helper.to_array(weight).squeeze(-1))
        added.append(onnx.numpy_helper.from_array(matrix, prefix + "_weight"))
        output = node.output[0] if len(node.input) < 3 else prefix + "_matmul"
        nodes.append(onnx.helper.make_node("MatMul", [prefix + "_weight", node.input[0]],
                                           [output], name=prefix + "_MatMul"))
        if len(node.input) >= 3:
            bias = onnx.numpy_helper.to_array(weights[node.input[2]]).reshape(-1, 1)
            added.append(onnx.numpy_helper.from_array(bias, prefix + "_bias"))
            nodes.append(onnx.helper.make_node("Add", [output, prefix + "_bias"],
                                               list(node.output), name=prefix + "_Add"))
        count += 1
    if not count:
        raise ValueError("No eligible pointwise convolutions")
    del model.graph.node[:]
    model.graph.node.extend(nodes)
    used = {name for node in nodes for name in node.input} | {v.name for v in model.graph.output}
    retained = [value for value in model.graph.initializer if value.name in used]
    del model.graph.initializer[:]
    model.graph.initializer.extend(retained + added)
    print(json.dumps({"pointwise_convolutions_replaced": count}), flush=True)
    return model


def convert_spatial(model, exclude_prefixes=(), max_input_channels=None):
    """Expand constant ungrouped 1D convolutions into FP32 windows and MatMul."""
    import numpy as np
    weights = {value.name: value for value in model.graph.initializer}
    overridable = {value.name for value in model.graph.input}
    nodes, added, count = [], [], 0
    for node in model.graph.node:
        attrs = {attr.name: onnx.helper.get_attribute_value(attr) for attr in node.attribute}
        weight = weights.get(node.input[1]) if node.op_type == "Conv" and not node.domain else None
        eligible = (weight is not None and len(weight.dims) == 3
                    and weight.data_type == onnx.TensorProto.FLOAT
                    and not node.name.startswith(tuple(exclude_prefixes))
                    and (max_input_channels is None or weight.dims[1] <= max_input_channels)
                    and weight.dims[-1] > 1 and weight.name not in overridable
                    and attrs.get("group", 1) == 1 and attrs.get("strides", [1]) == [1]
                    and attrs.get("auto_pad", b"NOTSET") in (b"NOTSET", b"VALID")
                    and (len(node.input) < 3 or (node.input[2] in weights and node.input[2] not in overridable)))
        if not eligible:
            nodes.append(node)
            continue
        prefix = f"elaina_spatial_{count}"
        def constant(suffix, value):
            name = prefix + suffix
            added.append(onnx.numpy_helper.from_array(np.asarray(value), name))
            return name
        def operation(kind, inputs, suffix):
            name = prefix + suffix
            nodes.append(onnx.helper.make_node(kind, inputs, [name], name=name))
            return name
        pads = attrs.get("pads", [0, 0])
        source = node.input[0]
        if any(pads):
            source = operation("Pad", [source, constant("_pads", np.array(
                [0, 0, pads[0], 0, 0, pads[1]], dtype=np.int64))], "_padded")
        kernel = weight.dims[-1]
        dilation = attrs.get("dilations", [1])[0]
        axis = constant("_axis", np.array([2], dtype=np.int64))
        windows = []
        for index in range(kernel):
            start = constant(f"_start{index}", np.array([index * dilation], dtype=np.int64))
            end = constant(f"_end{index}", np.array(
                [-(kernel - 1 - index) * dilation if index < kernel - 1 else np.iinfo(np.int64).max],
                dtype=np.int64))
            windows.append(operation("Slice", [source, start, end, axis], f"_window{index}"))
        stacked = prefix + "_windows"
        nodes.append(onnx.helper.make_node("Concat", windows, [stacked], axis=1, name=stacked))
        matrix = onnx.numpy_helper.to_array(weight).transpose(0, 2, 1).reshape(weight.dims[0], -1).copy()
        matrix_name = constant("_weight", matrix)
        output = node.output[0] if len(node.input) < 3 else prefix + "_matmul"
        nodes.append(onnx.helper.make_node("MatMul", [matrix_name, stacked], [output], name=prefix + "_MatMul"))
        if len(node.input) >= 3:
            bias = constant("_bias", onnx.numpy_helper.to_array(weights[node.input[2]]).reshape(-1, 1))
            nodes.append(onnx.helper.make_node("Add", [output, bias], list(node.output), name=prefix + "_Add"))
        count += 1
    if not count:
        raise ValueError("No eligible spatial convolutions")
    del model.graph.node[:]
    model.graph.node.extend(nodes)
    used = {name for node in nodes for name in node.input} | {v.name for v in model.graph.output}
    retained = [value for value in model.graph.initializer if value.name in used]
    del model.graph.initializer[:]
    model.graph.initializer.extend(retained + added)
    print(json.dumps({"spatial_convolutions_replaced": count}), flush=True)
    return model


def convert_decoder(model):
    """Convert an extracted decoder, avoiding FP16 round trips outside it."""
    from onnxruntime.transformers.float16 import convert_float_to_float16
    selected = [node for node in model.graph.node if node.name.startswith("/dec/")]
    if not selected:
        raise ValueError("No decoder nodes found in this export")
    outside = [node for node in model.graph.node if not node.name.startswith("/dec/")]
    produced = {name for node in selected for name in node.output}
    needed = {name for node in selected for name in node.input if name}
    consumed_outside = {name for node in outside for name in node.input}
    initializers = {value.name: value for value in model.graph.initializer}
    exclusive_weights = (needed & initializers.keys()) - consumed_outside
    boundaries = needed - produced - exclusive_weights
    outputs = produced & (consumed_outside | {value.name for value in model.graph.output})
    inferred = onnx.shape_inference.infer_shapes(model)
    types = {value.name: value for values in
             (inferred.graph.input, inferred.graph.output, inferred.graph.value_info)
             for value in values}
    for name, value in initializers.items():
        types.setdefault(name, onnx.helper.make_tensor_value_info(name, value.data_type, value.dims))
    decoder = onnx.helper.make_model(
        onnx.helper.make_graph(selected, "decoder", [types[name] for name in sorted(boundaries)],
                               [types[name] for name in sorted(outputs)],
                               [initializers[name] for name in sorted(exclusive_weights)],
                               value_info=[value for name, value in types.items()
                                           if name in produced - outputs]),
        opset_imports=copy.deepcopy(model.opset_import),
    )
    decoder.ir_version = model.ir_version
    decoder = convert_float_to_float16(decoder, keep_io_types=True)
    del model.graph.node[:]
    model.graph.node.extend(outside)
    model.graph.node.extend(decoder.graph.node)
    retained_weights = [value for name, value in initializers.items() if name not in exclusive_weights]
    del model.graph.initializer[:]
    model.graph.initializer.extend(retained_weights)
    model.graph.initializer.extend(decoder.graph.initializer)
    retained_types = [value for value in model.graph.value_info if value.name not in produced]
    del model.graph.value_info[:]
    model.graph.value_info.extend(retained_types)
    model.graph.value_info.extend(decoder.graph.value_info)
    return model


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--mode", choices=("fp16", "fp16-decoder", "fp32-matmul", "fp32-spatial", "int8"), required=True)
    parser.add_argument("--exclude-prefix", action="append", default=[],
                        help="Skip node-name prefixes in fp32-spatial mode; repeatable")
    parser.add_argument("--max-input-channels", type=int,
                        help="Bound the expanded input width in fp32-spatial mode")
    args = parser.parse_args()
    if (args.exclude_prefix or args.max_input_channels is not None) and args.mode != "fp32-spatial":
        parser.error("Spatial filters require fp32-spatial mode")
    if args.max_input_channels is not None and args.max_input_channels < 1:
        parser.error("--max-input-channels must be positive")
    if args.destination.exists() or args.destination.with_name(args.destination.name + ".data").exists():
        raise FileExistsError(args.destination)
    args.destination.parent.mkdir(parents=True, exist_ok=True)
    if args.mode == "int8":
        from onnxruntime.quantization import quantize_dynamic, QuantType
        quantize_dynamic(args.source, args.destination, weight_type=QuantType.QInt8,
                         per_channel=True, op_types_to_quantize=["MatMul"],
                         use_external_data_format=True)
    else:
        from onnxruntime.transformers.float16 import convert_float_to_float16
        from onnxruntime.transformers.onnx_model import OnnxModel
        model = onnx.load(str(args.source))
        names = set()
        for index, node in enumerate(model.graph.node):
            # The converter derives cast tensor names from node names. Unnamed
            # nodes in this export otherwise produce duplicate cast outputs.
            if not node.name or node.name in names:
                node.name = f"elaina_candidate_node_{index}"
            names.add(node.name)
        # Keep the existing upstream binding contract; compute may use FP16.
        if args.mode == "fp16-decoder":
            model = convert_decoder(model)
        elif args.mode == "fp32-matmul":
            model = convert_pointwise(model)
        elif args.mode == "fp32-spatial":
            model = convert_spatial(model, args.exclude_prefix, args.max_input_channels)
        else:
            model = convert_float_to_float16(model, keep_io_types=True)
        # Conversion can append I/O casts after their consumers (acoustic graph).
        OnnxModel(model).topological_sort()
        onnx.save_model(model, str(args.destination), save_as_external_data=True,
                        all_tensors_to_one_file=True, location=args.destination.name + ".data",
                        size_threshold=1024)
    onnx.checker.check_model(str(args.destination))
    record = {"source_sha256": digest(args.source), "mode": args.mode,
              "exclude_prefixes": args.exclude_prefix,
              "max_input_channels": args.max_input_channels,
              "destination": str(args.destination.resolve())}
    args.destination.with_suffix(".json").write_text(json.dumps(record, indent=2))
    print(json.dumps(record), flush=True)


if __name__ == "__main__":
    main()
