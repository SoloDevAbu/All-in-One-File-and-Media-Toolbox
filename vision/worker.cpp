// Private little-endian pipe protocol. Only decoded RGB frames and
// authenticated model bytes enter this process. It never opens user files or
// writes output.
#define ORT_API_MANUAL_INIT
#define NOMINMAX
#include <algorithm>
#include <allheaders.h>
#include <cmath>
#include <iostream>
#include <memory>
#include <onnxruntime_cxx_api.h>
#include <optional>
#include <sstream>
#include <tesseract/baseapi.h>
#include <tesseract/resultiterator.h>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#include <windows.h>
#else
#include <dlfcn.h>
#endif

using Bytes = std::vector<unsigned char>;
using Image = std::unique_ptr<PIX, void (*)(PIX *)>;
static Image own(PIX *p) {
  if (!p)
    throw std::runtime_error("Image allocation failed");
  return Image(p, [](PIX *p) { pixDestroy(&p); });
}
struct Result {
  double score = -1;
  std::string body;
};

static std::string recognize(tesseract::TessBaseAPI &api, const Bytes &pixels,
                             int w, int h, unsigned flags) {
  auto gray = own(pixCreate(w, h, 8));
  for (int y = 0; y < h; ++y) {
    auto row = pixGetData(gray.get()) + y * pixGetWpl(gray.get());
    for (int x = 0; x < w; ++x) {
      auto p = &pixels[3 * (y * w + x)];
      SET_DATA_BYTE(row, x, (77 * p[0] + 150 * p[1] + 29 * p[2]) >> 8);
    }
  }
  if (flags & 1)
    gray = own(pixMedianFilter(gray.get(), 3, 3));
  if (flags & 2)
    gray = own(pixContrastTRC(nullptr, gray.get(), 1.0));
  Result best;
  for (int turns : {0, 2, 1, 3}) {
    auto src = own(pixRotateOrth(gray.get(), turns));
    float angle = 0, confidence = 0;
    auto binary = own(pixThresholdToBinary(src.get(), 160));
    if ((flags & 4) && !pixFindSkew(binary.get(), &angle, &confidence) &&
        confidence > 1 && std::abs(angle) > 0.08 && std::abs(angle) < 8) {
      angle *= 0.01745329252f;
      src = own(pixRotate(src.get(), angle, L_ROTATE_AREA_MAP, L_BRING_IN_WHITE,
                          0, 0));
    } else
      angle = 0;
    api.SetImage(src.get());
    api.SetSourceResolution(300);
    api.SetPageSegMode(h > 600 && w > 600 ? tesseract::PSM_AUTO
                                          : tesseract::PSM_SINGLE_BLOCK);
    if (api.Recognize(nullptr))
      throw std::runtime_error("Recognition failed");
    std::unique_ptr<tesseract::ResultIterator> it(api.GetIterator());
    std::ostringstream out;
    out << turns << ' ' << angle << '\n';
    double sum = 0;
    int chars = 0;
    if (it)
      do {
        constexpr auto level = tesseract::RIL_WORD;
        int x, y, x2, y2;
        std::unique_ptr<char[]> raw(it->GetUTF8Text(level));
        if (!raw || !raw[0] || !it->BoundingBox(level, &x, &y, &x2, &y2))
          continue;
        std::string word(raw.get());
        for (auto &c : word)
          if (static_cast<unsigned char>(c) < 32)
            c = ' ';
        auto conf = it->Confidence(level);
        chars += static_cast<int>(word.size());
        sum += conf * word.size();
        out << x << ' ' << y << ' ' << x2 << ' ' << y2 << ' ' << int(conf)
            << ' ' << it->IsAtBeginningOf(tesseract::RIL_TEXTLINE) << ' '
            << word << '\n';
        if (out.tellp() > 2000000)
          throw std::runtime_error("Too many words");
      } while (it->Next(tesseract::RIL_WORD));
    double score = sum / std::max(chars, 1);
    if (score > best.score)
      best = {score, out.str()};
    if (!(flags & 8) || (score > 88 && chars >= 6))
      break;
  }
  api.Clear();
  return best.body;
}

static std::string segment(Ort::Session &session, const Bytes &pixels) {
  constexpr size_t n = 320 * 320;
  float peak =
      std::max(1, int(*std::max_element(pixels.begin(), pixels.end())));
  std::vector<float> data(n * 3);
  constexpr float mean[] = {.485f, .456f, .406f}, sd[] = {.229f, .224f, .225f};
  for (size_t i = 0; i < n; i++)
    for (size_t c = 0; c < 3; c++)
      data[c * n + i] = (pixels[i * 3 + c] / peak - mean[c]) / sd[c];
  int64_t shape[] = {1, 3, 320, 320};
  auto memory =
      Ort::MemoryInfo::CreateCpu(OrtArenaAllocator, OrtMemTypeDefault);
  auto input = Ort::Value::CreateTensor<float>(memory, data.data(), data.size(),
                                               shape, 4);
  Ort::AllocatorWithDefaultOptions alloc;
  auto in = session.GetInputNameAllocated(0, alloc),
       out = session.GetOutputNameAllocated(0, alloc);
  const char *i = in.get(), *o = out.get();
  auto mask = session.Run(Ort::RunOptions{nullptr}, &i, &input, 1, &o, 1);
  if (mask.at(0).GetTensorTypeAndShapeInfo().GetElementCount() != n)
    throw std::runtime_error("Invalid mask");
  auto a = mask[0].GetTensorData<float>();
  auto range = std::minmax_element(a, a + n);
  float lo = *range.first, span = *range.second - lo;
  std::string result(n, 0);
  for (size_t k = 0; k < n; k++)
    result[k] =
        char(std::lround(255 * (span > 0.01f ? (a[k] - lo) / span : a[k])));
  return result;
}

#ifdef _WIN32
int wmain(int argc, wchar_t **argv) try {
  _setmode(_fileno(stdin), _O_BINARY);
  _setmode(_fileno(stdout), _O_BINARY);
#else
int main(int argc, char **argv) try {
#endif
  if (argc != 2 && argc != 3)
    return 2;
  std::ios::sync_with_stdio(false);
  auto read = [](void *p, size_t n) {
    return bool(std::cin.read(static_cast<char *>(p), n));
  };
  uint32_t size;
  if (!read(&size, 4) || !size || size > 180000000)
    return 3;
  Bytes model(size);
  if (!read(model.data(), size))
    return 3;
  std::unique_ptr<tesseract::TessBaseAPI> api;
  std::optional<Ort::Env> env;
  std::optional<Ort::Session> session;
  if (argc == 2) {
    setMsgSeverity(L_SEVERITY_NONE);
    api = std::make_unique<tesseract::TessBaseAPI>();
    std::string language;
    for (auto c = argv[1]; *c; c++) {
      if (*c < 'a' || *c > 'z' || language.size() >= 8)
        return 4;
      language.push_back(static_cast<char>(*c));
    }
    if (api->Init(reinterpret_cast<char *>(model.data()), size,
                  language.c_str(), tesseract::OEM_LSTM_ONLY, nullptr, 0,
                  nullptr, nullptr, false, nullptr))
      return 4;
  } else {
#ifdef _WIN32
    auto lib = LoadLibraryExW(argv[2], nullptr,
                              LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR |
                                  LOAD_LIBRARY_SEARCH_SYSTEM32);
    auto base = lib ? reinterpret_cast<decltype(&OrtGetApiBase)>(
                          GetProcAddress(lib, "OrtGetApiBase"))
                    : nullptr;
#else
    auto lib = dlopen(argv[2], RTLD_LOCAL | RTLD_NOW);
    auto base = lib ? reinterpret_cast<decltype(&OrtGetApiBase)>(
                          dlsym(lib, "OrtGetApiBase"))
                    : nullptr;
#endif
    if (!base || !base()->GetApi(ORT_API_VERSION))
      return 5;
    Ort::InitApi(base()->GetApi(ORT_API_VERSION));
    env.emplace(ORT_LOGGING_LEVEL_ERROR, "vision");
    env->DisableTelemetryEvents();
    Ort::SessionOptions opts;
    opts.DisableCpuMemArena();
    opts.DisableMemPattern();
    opts.SetIntraOpNumThreads(1);
    opts.SetInterOpNumThreads(1);
    session.emplace(*env, model.data(), size, opts);
  }
  Bytes().swap(model);
  std::cout.put('V').flush();
  uint32_t frame[3];
  while (read(frame, sizeof(frame))) {
    auto w = frame[0], h = frame[1];
    if (!w || !h || w > 3200 || h > 3200 || (!api && (w != 320 || h != 320)))
      return 6;
    Bytes rgb(w * h * 3);
    if (!read(rgb.data(), rgb.size()))
      return 7;
    auto result =
        api ? recognize(*api, rgb, w, h, frame[2]) : segment(*session, rgb);
    size = static_cast<uint32_t>(result.size());
    std::cout.write(reinterpret_cast<char *>(&size), 4)
        .write(result.data(), size)
        .flush();
  }
  return 0;
} catch (...) {
  return 8;
}
