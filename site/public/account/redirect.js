(function () {
  var params = new URLSearchParams(location.search);
  var safe = new URLSearchParams();
  var tier = params.get("tier");
  var period = params.get("period");
  var payment = params.get("payment");
  var order = params.get("order");
  if (tier === "plus" || tier === "elisey_pro") safe.set("tier", tier);
  if (period === "1m" || period === "3m" || period === "6m" || period === "1y") safe.set("period", period);
  if (payment === "success" || payment === "failed") safe.set("payment", payment);
  if (order && /^[0-9a-f-]{36}$/i.test(order)) safe.set("order", order);
  var qs = safe.toString();
  location.replace("../#account" + (qs ? "?" + qs : ""));
})();
