//! OpenSeeFace's model files, made readable for tract.
//!
//! The files were saved by onnxruntime with its own `FusedConv`, a convolution with its
//! activation folded in. Plain ONNX readers know only the two parts it was made from, so each
//! one is opened up again before the model is built; the numbers stay exactly the same.

use std::path::Path;

use sha2::{Digest, Sha256};
use tract_onnx::pb::{self, NodeProto, TensorProto};
use tract_onnx::prelude::*;

/// A model ready to run on one picture at a time.
pub type Runnable = Arc<TypedRunnableModel>;

/// One file FluxTuber knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Known {
    /// The file name, as in OpenSeeFace's `models` folder.
    pub file: &'static str,
    /// Its SHA-256 sum, so a broken or changed file is noticed before it is run.
    pub sha256: &'static str,
    /// The side of the square picture it takes.
    pub side: usize,
}

/// Finds faces in the whole picture.
pub const DETECTION: Known = Known {
    file: "mnv3_detection_opt.onnx",
    sha256: "0e8e4806766d85ab067a52c7af0dcb59eb7f9dfe580b44f20a8e6ab712d89809",
    side: 224,
};

/// Finds 66 points on one face: the quickest of OpenSeeFace's landmark models.
pub const LANDMARKS_FAST: Known = Known {
    file: "lm_model0_opt.onnx",
    sha256: "43c9c58f03701cc15b8423c49b78af348a6397334d348887e0fda59013275c29",
    side: 224,
};

/// The same, slower and more exact; OpenSeeFace's own default.
pub const LANDMARKS_EXACT: Known = Known {
    file: "lm_model3_opt.onnx",
    sha256: "5aa0ab2594acaf2e1d3916a8de592cffeb1f1a7a7f778cad2f37948bff6549d1",
    side: 224,
};

/// Finds the pupil in a picture of one eye.
pub const GAZE: Known = Known {
    file: "mnv3_gaze32_split_opt.onnx",
    sha256: "1d49e9675cfda0cc26a2e7758af2105c50141753c6e538f0dbafcf651a03a6c0",
    side: 32,
};

/// Every file FluxTuber can use.
pub const ALL: [Known; 4] = [DETECTION, LANDMARKS_FAST, LANDMARKS_EXACT, GAZE];

/// What went wrong with a model file.
#[derive(Debug)]
pub enum ModelError {
    /// The file is not in the folder.
    Missing(&'static str),
    /// The file is there but is not the one FluxTuber knows.
    Changed(&'static str),
    /// The file could not be read or built.
    Broken(&'static str, String),
}

impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(file) => write!(f, "{file} is not in the models folder"),
            Self::Changed(file) => write!(f, "{file} is not the file FluxTuber knows"),
            Self::Broken(file, why) => write!(f, "{file} could not be opened: {why}"),
        }
    }
}

impl std::error::Error for ModelError {}

/// The SHA-256 sum of some bytes, as lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `true` when the folder has this file and it is the known one.
pub fn is_ready(dir: &Path, known: Known) -> bool {
    std::fs::read(dir.join(known.file)).is_ok_and(|b| sha256_hex(&b) == known.sha256)
}

/// Reads, checks and builds one model from the folder.
pub fn load(dir: &Path, known: Known) -> Result<Runnable, ModelError> {
    let bytes = std::fs::read(dir.join(known.file)).map_err(|_| ModelError::Missing(known.file))?;
    if sha256_hex(&bytes) != known.sha256 {
        return Err(ModelError::Changed(known.file));
    }
    build(&bytes, known).map_err(|e| ModelError::Broken(known.file, e.to_string()))
}

/// Builds a model from the bytes of its file, with no check of the sum.
pub fn build(bytes: &[u8], known: Known) -> TractResult<Runnable> {
    let onnx = tract_onnx::onnx();
    let mut proto = onnx.proto_model_for_read(&mut &bytes[..])?;
    unfuse(&mut proto)?;
    onnx.model_for_proto_model(&proto)?
        .with_input_fact(0, f32::fact([1, 3, known.side, known.side]).into())?
        .into_optimized()?
        .into_runnable()
}

fn scalar(name: String, value: f32) -> TensorProto {
    TensorProto {
        dims: vec![],
        // FLOAT in ONNX's list of types.
        data_type: 1,
        float_data: vec![value],
        name,
        ..TensorProto::default()
    }
}

/// Opens every `FusedConv` up into a `Conv` and its activation. Returns how many there were.
pub fn unfuse(model: &mut pb::ModelProto) -> TractResult<usize> {
    let Some(graph) = model.graph.as_mut() else {
        return Ok(0);
    };
    let mut nodes = Vec::with_capacity(graph.node.len());
    let mut opened = 0;
    for node in std::mem::take(&mut graph.node) {
        if node.domain != "com.microsoft" || node.op_type != "FusedConv" {
            nodes.push(node);
            continue;
        }
        let (activation, conv): (Vec<_>, Vec<_>) = node
            .attribute
            .into_iter()
            .partition(|a| a.name == "activation" || a.name == "activation_params");
        let kind = activation
            .iter()
            .find(|a| a.name == "activation")
            .map(|a| String::from_utf8_lossy(&a.s).into_owned())
            .unwrap_or_default();
        let params = activation
            .iter()
            .find(|a| a.name == "activation_params")
            .map(|a| a.floats.clone())
            .unwrap_or_default();
        let between = format!("{}_conv", node.name);
        nodes.push(NodeProto {
            input: node.input,
            output: vec![between.clone()],
            name: between.clone(),
            op_type: "Conv".into(),
            attribute: conv,
            ..NodeProto::default()
        });
        let name = format!("{}_activation", node.name);
        let input = match (kind.as_str(), params.as_slice()) {
            ("Relu", _) => vec![between],
            ("Clip", [low, high]) => {
                let (lo, hi) = (format!("{name}_low"), format!("{name}_high"));
                graph.initializer.push(scalar(lo.clone(), *low));
                graph.initializer.push(scalar(hi.clone(), *high));
                vec![between, lo, hi]
            }
            _ => {
                return Err(TractError::msg(format!(
                    "FusedConv {} has an activation FluxTuber does not know: {kind}",
                    node.name
                )));
            }
        };
        nodes.push(NodeProto {
            input,
            output: node.output,
            name,
            op_type: kind,
            ..NodeProto::default()
        });
        opened += 1;
    }
    graph.node = nodes;
    Ok(opened)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tract_onnx::pb::{AttributeProto, GraphProto, ModelProto};

    fn fused(name: &str, activation: &str, params: Vec<f32>) -> NodeProto {
        NodeProto {
            input: vec!["x".into(), "w".into()],
            output: vec![format!("{name}_out")],
            name: name.into(),
            op_type: "FusedConv".into(),
            domain: "com.microsoft".into(),
            attribute: vec![
                AttributeProto {
                    name: "activation".into(),
                    s: activation.as_bytes().to_vec(),
                    ..AttributeProto::default()
                },
                AttributeProto {
                    name: "activation_params".into(),
                    floats: params,
                    ..AttributeProto::default()
                },
                AttributeProto {
                    name: "group".into(),
                    i: 4,
                    ..AttributeProto::default()
                },
            ],
            ..NodeProto::default()
        }
    }

    fn model(nodes: Vec<NodeProto>) -> ModelProto {
        ModelProto {
            graph: Some(GraphProto {
                node: nodes,
                ..GraphProto::default()
            }),
            ..ModelProto::default()
        }
    }

    #[test]
    fn a_fused_conv_becomes_a_conv_and_its_activation() {
        let mut m = model(vec![
            fused("a", "Relu", vec![]),
            fused("b", "Clip", vec![0.0, 6.0]),
        ]);
        assert_eq!(unfuse(&mut m).ok(), Some(2));
        let g = m
            .graph
            .as_ref()
            .map(|g| (g.node.clone(), g.initializer.clone()));
        let Some((nodes, init)) = g else {
            panic!("no graph")
        };
        let kinds: Vec<_> = nodes.iter().map(|n| n.op_type.as_str()).collect();
        assert_eq!(kinds, ["Conv", "Relu", "Conv", "Clip"]);
        assert!(nodes.iter().all(|n| n.domain.is_empty()));
        // The convolution keeps its own settings and loses the activation's.
        let names: Vec<_> = nodes[0].attribute.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["group"]);
        // Each part feeds the next, and the last gives what the fused one gave.
        assert_eq!(nodes[0].output, nodes[1].input);
        assert_eq!(nodes[1].output, ["a_out"]);
        assert_eq!(nodes[3].input[0], nodes[2].output[0]);
        assert_eq!(nodes[3].output, ["b_out"]);
        let bounds: Vec<_> = init.iter().map(|t| t.float_data[0]).collect();
        assert_eq!(bounds, [0.0, 6.0]);
        assert_eq!(
            nodes[3].input[1..],
            [init[0].name.clone(), init[1].name.clone()]
        );
    }

    #[test]
    fn an_unknown_activation_is_refused() {
        let mut m = model(vec![fused("a", "LeakyRelu", vec![0.1])]);
        assert!(unfuse(&mut m).is_err());
        let mut m = model(vec![fused("a", "Clip", vec![1.0])]);
        assert!(unfuse(&mut m).is_err(), "Clip needs both bounds");
    }

    #[test]
    fn other_nodes_stay_as_they_are() {
        let plain = NodeProto {
            op_type: "Add".into(),
            name: "add".into(),
            ..NodeProto::default()
        };
        let mut m = model(vec![plain.clone()]);
        assert_eq!(unfuse(&mut m).ok(), Some(0));
        assert_eq!(m.graph.map(|g| g.node), Some(vec![plain]));
    }

    #[test]
    fn sums_are_hex() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
