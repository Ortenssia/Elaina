import os
from psd_tools import PSDImage

psd_path = r"C:\Users\20476\Pictures\Elaina\seethrough_00001_psd_vjemn_1779222953\seethrough_00001.psd"

def inspect_psd(file_path):
    if not os.path.exists(file_path):
        print(f"File not found: {file_path}")
        return
        
    print(f"Loading PSD: {file_path}...")
    try:
        psd = PSDImage.open(file_path)
        print(f"PSD Dimensions: {psd.width}x{psd.height}")
        print("Layer Structure:")
        
        # Recursive function to print layers
        def print_layers(layer_list, indent=0):
            for layer in layer_list:
                prefix = "  " * indent
                if layer.is_group():
                    print(f"{prefix}[Group] {layer.name}")
                    print_layers(layer, indent + 1)
                else:
                    print(f"{prefix}- [Layer] {layer.name} (Size: {layer.width}x{layer.height}, Position: x={layer.left}, y={layer.top})")
                    
        print_layers(psd)
    except Exception as e:
        print(f"Error inspecting PSD: {e}")

if __name__ == "__main__":
    inspect_psd(psd_path)
